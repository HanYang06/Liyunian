//! M6 集成样例：删除确认模态流（`samples::confirm`）。
//!
//! 一个"记录操作"薄页面，只组合 `gelv_components` / `gelv_ui` 的公开 API：
//! - 页面动作行按「详情（Popover）→ 操作（Menu）→ 删除…（Dialog 触发者）」排列，破坏性动作放最后；
//! - `Dialog` 危险确认：`DialogSize::Md`、描述"删除后无法恢复"、动作 [取消, 删除（danger，最后）]、
//!   不显示标题行关闭按钮（初始焦点安全落在「取消」）、Esc 关闭（`DismissReason::Escape`）、
//!   遮罩点击不关闭（`dismiss_on_outside_press(false)`）——焦点陷阱/初始焦点/opener 归还由运行时 Modal
//!   焦点作用域提供；
//! - `Popover` 详情面板：`focus_content(true)` 打开时焦点进入内容按钮「关闭详情」，Esc / 外部点击关闭
//!   （`dismiss_on_outside_press(true)`），关闭后焦点归还「详情」触发器；
//! - `Menu` 「操作」菜单：打开时焦点进入菜单面板（roving 纵向），方向键跳过禁用项与分隔条，
//!   Enter/Space 选择启用项（重命名/复制链接/归档）；「导出」禁用；选择后关闭菜单并弹 Toast；
//! - 确认删除后记录标记为已删除并弹出带「撤销」动作的危险语气 Toast（可关闭）；撤销后恢复记录并弹成功
//!   Toast；Toast 按钮（动作/关闭）由运行时登记为窗口焦点目标并暂停计时；
//! - 页面状态只含开关/已删除标记/Toast 宿主与事件日志（`log` 供样例测试读回），不引入存储/网络。
//!
//! 键盘-only 验收（`tests/confirm.rs`）：Tab 到「详情」Enter 开 Popover → Esc 关（焦点回触发器）→
//! Enter 再开 → 外部点击关 → Enter 再开 → Esc 关 → Tab 到「操作」Enter 开 Menu → ↓↓ 跳过禁用「导出」
//! 落到「归档」→ Enter 归档并弹 Toast → Tab 到「删除…」Enter 开 Dialog → Enter 落在初始焦点「取消」
//! 取消 → Enter 重开（证明焦点归还打开它的触发器）→ Tab/Shift+Tab 在陷阱内循环 → 外部点击不关闭 →
//! Tab 到「删除」Enter 确认 → 删除 + 危险 Toast → Tab 到 Toast「撤销」动作 Enter 撤销恢复。

use gelv_components::{
    Button, Dialog, DialogSize, DismissReason, Element, HStack, Menu, MenuEntry, MenuItem,
    OverlayAlign, OverlayPlacement, OverlaySide, Popover, SizeRule, Surface, Text, TextTone, Toast,
    ToastEndReason, ToastHost, ToastHostState, ToastId, VStack, tokens,
};
use std::cell::RefCell;

use gelv_ui::box_model::FillWeight;

thread_local! {
    // Toast 宿主状态（底层含 Rc，非 Send；样例与组件测试同一做法放线程本地，页面状态保持可跨线程克隆）。
    static TOASTS: RefCell<Option<ToastHostState<ConfirmMsg>>> = const { RefCell::new(None) };
}

/// 当前线程的样例 Toast 宿主句柄（首次调用创建；传给页面 `ToastHost::new`）。
///
/// `ToastHostState<M>` 非 `Send`（内部 `Rc`），而 `ViewSession`/页面状态要求可发送；样例把它放在线程本地，
/// `ConfirmState` 只保留可发送的页面标记/日志。多窗口/多次创建会话的测试可在开始前调用
/// `reset_toasts()` 清空句柄（旧句柄上的未完成 Toast 不再进入新页面）。
#[must_use]
pub fn toast_host() -> ToastHostState<ConfirmMsg> {
    TOASTS.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

/// 重置当前线程的样例 Toast 宿主（创建新句柄；供多会话测试重置样例）。
pub fn reset_toasts() {
    TOASTS.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// 菜单可选项（闭集样例键；`Eq` 供 Menu 重复 key 诊断）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfirmAction {
    /// 重命名记录。
    Rename,
    /// 复制记录链接。
    CopyLink,
    /// 归档记录。
    Archive,
    /// 导出（样例中禁用）。
    Export,
    /// 另存为。
    SaveAs,
}

/// 样例消息：浮层开关/关闭协议、菜单选择、删除确认流与 Toast 事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmMsg {
    /// Popover 打开/关闭请求（页面触发者发 `true`；组件不代发）。
    PopoverOpen(bool),
    /// Popover 关闭请求（Esc / 外部点击 / 内容按钮）。
    PopoverDismiss(DismissReason),
    /// Menu 打开/关闭请求（页面触发者发 `true`）。
    MenuOpen(bool),
    /// Menu 关闭请求（Esc / 外部点击 / 父层关闭）。
    MenuDismiss(DismissReason),
    /// Menu 选择启用项（重命名/复制链接/归档）。
    MenuSelected(ConfirmAction),
    /// 页面「删除…」触发器：打开删除确认 Dialog。
    OpenDialog,
    /// Dialog 打开/关闭请求（关闭协议兜底；页面通常由 Cancel/Confirm/Dismiss 改状态）。
    DialogOpen(bool),
    /// Dialog 关闭请求（Esc 等；`dialog.md` 唯一关闭消息）。
    DialogDismiss(DismissReason),
    /// 点击 Dialog「取消」。
    CancelDelete,
    /// 点击 Dialog「删除」（危险动作，位于动作行最后）。
    ConfirmDelete,
    /// Toast 动作「撤销」。
    UndoDelete,
    /// Toast 被宿主移除（超时/动作/关闭；样例只记日志）。
    ToastRemoved(ToastId, ToastEndReason),
}

/// 样例页面状态（薄：开关、已删除标记与事件日志）。
#[derive(Clone)]
#[allow(clippy::struct_excessive_bools)] // popover_open/menu_open/dialog_open/deleted 是独立的页面浮层/记录标记。
pub struct ConfirmState {
    /// 「详情」Popover 是否打开（父层持有）。
    pub popover_open: bool,
    /// 「操作」Menu 是否打开（父层持有）。
    pub menu_open: bool,
    /// 删除确认 Dialog 是否打开（父层持有）。
    pub dialog_open: bool,
    /// 记录是否已删除（确认删除置 true；Toast「撤销」恢复 false）。
    pub deleted: bool,
    /// 样例事件日志（供真实窗口测试断言键盘/焦点/关闭协议）。
    pub log: Vec<String>,
}

impl ConfirmState {
    /// 初始页面状态：全部浮层关闭、记录未删除、无 Toast、日志为空。
    #[must_use]
    pub fn new() -> Self {
        Self {
            popover_open: false,
            menu_open: false,
            dialog_open: false,
            deleted: false,
            log: Vec::new(),
        }
    }

    /// 记录标题：已删除时显示"已删除：…"，否则原文件名。
    #[must_use]
    pub fn record_title(&self) -> &'static str {
        if self.deleted {
            "已删除：季度报告.pdf"
        } else {
            "季度报告.pdf"
        }
    }
}

impl Default for ConfirmState {
    fn default() -> Self {
        Self::new()
    }
}

/// 关闭原因 → 稳定日志标签（DismissReason 为公共闭集/非穷尽枚举时保留兜底）。
fn reason_label(reason: DismissReason) -> &'static str {
    match reason {
        DismissReason::Escape => "escape",
        DismissReason::OutsidePress => "outside-press",
        DismissReason::CloseButton => "close-button",
        _ => "other",
    }
}

/// 菜单动作 → 日志/提示标签。
fn action_label(action: ConfirmAction) -> &'static str {
    match action {
        ConfirmAction::Rename => "rename",
        ConfirmAction::CopyLink => "copy-link",
        ConfirmAction::Archive => "archive",
        ConfirmAction::Export => "export",
        ConfirmAction::SaveAs => "save-as",
    }
}

/// 页面更新：只改样例状态、经 Toast 宿主投递反馈并记录日志；不直接操作浮层/焦点。
///
/// # Panics
///
/// 样例内建 Toast 文案固定且非空；若文案被改成空串，`Toast::validate().expect(...)` 会 panic（开发者错误）。
/// 纯状态机（不执行异步/存储）：只改样例页面标记与日志，Toast 经线程本地宿主投递；浮层焦点/开关由页面驱动。
#[allow(clippy::needless_pass_by_value)] // 与 ViewHost 的 update 回调以值传入消息保持一致，便于测试/页面直接调用。
pub fn update(state: &mut ConfirmState, message: ConfirmMsg) {
    match message {
        ConfirmMsg::PopoverOpen(open) => {
            if open {
                state.popover_open = true;
                state.log.push("popover:open".to_owned());
            }
        }
        ConfirmMsg::PopoverDismiss(reason) => {
            state.popover_open = false;
            state
                .log
                .push(format!("popover:dismiss:{}", reason_label(reason)));
        }
        ConfirmMsg::MenuOpen(open) => {
            if open {
                state.menu_open = true;
                state.log.push("menu:open".to_owned());
            }
        }
        ConfirmMsg::MenuDismiss(reason) => {
            state.menu_open = false;
            state
                .log
                .push(format!("menu:dismiss:{}", reason_label(reason)));
        }
        ConfirmMsg::MenuSelected(action) => {
            state.menu_open = false;
            state
                .log
                .push(format!("menu:select:{}", action_label(action)));
            let toast = match action {
                ConfirmAction::Rename => Toast::info("已进入重命名"),
                ConfirmAction::CopyLink => Toast::info("已复制链接"),
                ConfirmAction::Archive => Toast::info("已归档「季度报告.pdf」"),
                ConfirmAction::Export | ConfirmAction::SaveAs => {
                    Toast::info("已保存「季度报告.pdf」")
                }
            };
            toast_host().push(toast);
        }
        ConfirmMsg::OpenDialog => {
            state.dialog_open = true;
            state.log.push("dialog:open".to_owned());
        }
        ConfirmMsg::DialogOpen(open) => {
            if !open {
                state.dialog_open = false;
            }
        }
        ConfirmMsg::DialogDismiss(reason) => {
            state.dialog_open = false;
            state
                .log
                .push(format!("dialog:dismiss:{}", reason_label(reason)));
        }
        ConfirmMsg::CancelDelete => {
            state.dialog_open = false;
            state.log.push("dialog:cancel".to_owned());
        }
        ConfirmMsg::ConfirmDelete => {
            state.dialog_open = false;
            state.deleted = true;
            state.log.push("dialog:confirm".to_owned());
            let toast = Toast::danger("已删除「季度报告.pdf」")
                .action("撤销", ConfirmMsg::UndoDelete)
                .dismissible(true);
            toast.validate().expect("样例删除 Toast 必须通过组件校验");
            toast_host().push(toast);
        }
        ConfirmMsg::UndoDelete => {
            state.deleted = false;
            state.log.push("toast:undo".to_owned());
            let toast = Toast::success("已恢复「季度报告.pdf」");
            toast.validate().expect("样例恢复 Toast 必须通过组件校验");
            toast_host().push(toast);
        }
        ConfirmMsg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast:removed:{}:{}", id.value(), reason));
        }
    }
}

/// 样例视图：记录卡片 + 动作行（详情/操作/删除…，破坏性动作最后）+ Popover/Menu/Dialog/ToastHost。
pub fn view(state: &ConfirmState) -> Element<ConfirmMsg> {
    let details_trigger = Button::secondary("详情").on_press(ConfirmMsg::PopoverOpen(true));
    let details_popover = Popover::new(details_trigger)
        .open(state.popover_open)
        .content(
            VStack::<ConfirmMsg>::new()
                .gap(tokens::SPACE_3)
                .child(Text::body("季度报告.pdf"))
                .child(Text::caption("2026 年第三季度 · 2.4 MB").tone(TextTone::Secondary))
                .child(Text::caption("所有者：财务组").tone(TextTone::Secondary))
                .child(
                    Button::secondary("关闭详情")
                        .on_press(ConfirmMsg::PopoverDismiss(DismissReason::CloseButton)),
                ),
        )
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(ConfirmMsg::PopoverOpen)
        .on_dismiss(ConfirmMsg::PopoverDismiss);

    let menu_trigger = Button::secondary("操作").on_press(ConfirmMsg::MenuOpen(true));
    let actions_menu = Menu::<ConfirmAction, ConfirmMsg>::new(menu_trigger)
        .open(state.menu_open)
        .items([
            MenuEntry::item(MenuItem::new(ConfirmAction::Rename, "重命名")),
            MenuEntry::item(MenuItem::new(ConfirmAction::CopyLink, "复制链接").shortcut("Ctrl+C")),
            // 禁用项：方向键/焦点移动跳过（样例键盘流 ↓↓ 从「复制链接」跳过它落到「归档」）。
            MenuEntry::item(MenuItem::new(ConfirmAction::Export, "导出").disabled(true)),
            MenuEntry::item(MenuItem::new(ConfirmAction::Archive, "归档")),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new(ConfirmAction::SaveAs, "另存为")),
        ])
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .on_select(ConfirmMsg::MenuSelected)
        .on_open_change(ConfirmMsg::MenuOpen)
        .on_dismiss(ConfirmMsg::MenuDismiss);

    let delete_trigger = Button::danger("删除…").on_press(ConfirmMsg::OpenDialog);
    let dialog = Dialog::new("删除「季度报告.pdf」？")
        .open(state.dialog_open)
        .size(DialogSize::Md)
        .description(if state.deleted {
            "记录已删除；可先撤销后再删除。"
        } else {
            "删除后无法恢复；可从通知中撤销一次。"
        })
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .show_close_button(false)
        .actions([
            Button::secondary("取消").on_press(ConfirmMsg::CancelDelete),
            Button::danger("删除").on_press(ConfirmMsg::ConfirmDelete),
        ])
        .on_open_change(ConfirmMsg::DialogOpen)
        .on_dismiss(ConfirmMsg::DialogDismiss);

    let toast_host = ToastHost::new(toast_host()).on_remove(ConfirmMsg::ToastRemoved);

    Surface::flat()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_8)
        .child(
            VStack::<ConfirmMsg>::new()
                .gap(tokens::SPACE_5)
                .child(Text::title("文件操作"))
                .child(
                    Surface::raised().padding(tokens::SPACE_5).child(
                        VStack::<ConfirmMsg>::new()
                            .gap(tokens::SPACE_2)
                            .child(Text::title(state.record_title()))
                            .child(
                                Text::body("2026 年第三季度 · 2.4 MB").tone(TextTone::Secondary),
                            ),
                    ),
                )
                .child(
                    HStack::<ConfirmMsg>::new()
                        .gap(tokens::SPACE_2)
                        .child(details_popover)
                        .child(actions_menu)
                        .child(delete_trigger),
                )
                // Dialog 挂到页面树里（Modal 声明；open 由 dialog_open 驱动）。
                .child(dialog)
                .child(toast_host),
        )
        .into()
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// CPU 状态机：开关/取消/确认/撤销/关闭协议/Toast 移除日志与各状态视图静态校验（不启动 GPUI）。
    #[test]
    fn confirm_state_machine_and_views_validate_cpu() {
        reset_toasts();
        let mut state = ConfirmState::new();
        assert!(!state.popover_open && !state.menu_open && !state.dialog_open);
        assert!(!state.deleted);
        assert_eq!(state.log.len(), 0, "初始日志为空");
        assert_eq!(state.record_title(), "季度报告.pdf");
        assert!(view(&state).validate().is_ok(), "初始视图静态校验");

        update(&mut state, ConfirmMsg::PopoverOpen(true));
        assert!(state.popover_open);
        assert_eq!(state.log.last().map(String::as_str), Some("popover:open"));
        assert!(view(&state).validate().is_ok(), "Popover 打开视图合法");
        update(
            &mut state,
            ConfirmMsg::PopoverDismiss(DismissReason::Escape),
        );
        assert!(!state.popover_open);
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("popover:dismiss:escape")
        );

        update(&mut state, ConfirmMsg::MenuOpen(true));
        assert!(state.menu_open);
        update(&mut state, ConfirmMsg::MenuSelected(ConfirmAction::Archive));
        assert!(!state.menu_open, "选择后父层关闭菜单");
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("menu:select:archive")
        );
        update(&mut state, ConfirmMsg::MenuOpen(true));
        update(
            &mut state,
            ConfirmMsg::MenuDismiss(DismissReason::OutsidePress),
        );
        assert!(!state.menu_open);
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("menu:dismiss:outside-press")
        );
        update(&mut state, ConfirmMsg::OpenDialog);
        assert!(state.dialog_open);
        assert_eq!(state.log.last().map(String::as_str), Some("dialog:open"));
        // 取消：关闭而未删除。
        update(&mut state, ConfirmMsg::CancelDelete);
        assert!(!state.dialog_open && !state.deleted);
        assert_eq!(state.log.last().map(String::as_str), Some("dialog:cancel"));
        // 重开 → 确认：删除 + 唯一 confirm 日志；标题变化；视图合法。
        update(&mut state, ConfirmMsg::OpenDialog);
        update(&mut state, ConfirmMsg::ConfirmDelete);
        assert!(!state.dialog_open && state.deleted);
        assert_eq!(state.log.last().map(String::as_str), Some("dialog:confirm"));
        assert_eq!(state.record_title(), "已删除：季度报告.pdf");
        assert!(view(&state).validate().is_ok(), "已删除视图合法");
        // 关闭协议兜底（DialogDismiss Escape / DialogOpen(false)）。
        update(&mut state, ConfirmMsg::OpenDialog);
        update(&mut state, ConfirmMsg::DialogDismiss(DismissReason::Escape));
        assert!(!state.dialog_open);
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("dialog:dismiss:escape")
        );
        update(&mut state, ConfirmMsg::OpenDialog);
        update(&mut state, ConfirmMsg::DialogOpen(false));
        assert!(!state.dialog_open);
        // 撤销：恢复标记与标题；Toast 移除日志。
        update(&mut state, ConfirmMsg::UndoDelete);
        assert!(!state.deleted);
        assert_eq!(state.record_title(), "季度报告.pdf");
        assert_eq!(state.log.last().map(String::as_str), Some("toast:undo"));
        assert!(view(&state).validate().is_ok(), "撤销后视图合法");
        update(
            &mut state,
            ConfirmMsg::ToastRemoved(ToastId::new(9), ToastEndReason::Dismissed),
        );
        assert!(
            state
                .log
                .last()
                .is_some_and(|line| line.starts_with("toast:removed:9:")),
            "ToastRemoved 日志：{:?}",
            state.log.last()
        );
    }
}
