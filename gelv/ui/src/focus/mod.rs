//! 焦点、键盘与指针的平台无关模型（[focus-keyboard.md](../../../docs/design/liyunian-gelv/focus-keyboard.md) §2–§7）。
//!
//! 本模块只提供**纯逻辑模型与接口**：不接触 GPUI/窗口/绘制/组件，不调用消息回调，也没有全局可变状态；
//! 焦点、键盘与指针状态都由调用方（运行时/状态层/适配层）显式持有。真实窗口的 GPUI 事件归一化、
//! 命中解析与焦点环绘制由适配层/运行时接线任务完成（见 [README §14](../../../gelv/ui/README.md) 与
//! `docs/notes/2026-12-27/2026-12-27-focus-model.md`）。
//!
//! # 三块模型
//!
//! - [`FocusModel`]：窗口级焦点状态。焦点目标是稳定的 [`FocusId`]（运行时身份 key，不用坐标或下标）；
//!   Tab/Shift+Tab 按逻辑阅读顺序移动停靠点（运行时每帧按 lowering 顺序重排目标，卸载后重挂不漂移），不按 z 或坐标排序；复合控件用一个 [`FocusScope`]
//!   表达 roving 焦点（[`RovingFocus`]：轴、FollowFocus/OnConfirm、环绕、Home/End、typeahead）；
//!   带 `trap(true)` 的作用域是模态：背景目标对键盘/语义变为 inert，Tab 在模态内循环；作用域关闭时
//!   焦点归还 `opener`；焦点目标被禁用/移除/卸载时按「roving 组入口 → 最近合法祖先 → 浮层打开者 →
//!   顶层模态内首个合法项 → 窗口默认 → 首个停靠点」回退。`focus-visible` 只由来源决定：指针聚焦不显示环，
//!   键盘/辅助技术/程序化聚焦显示；文本输入总是保留可见光标（[`FocusModel::caret_visible`]）。
//! - [`KeyDispatcher`]：平台无关的 [`KeyEvent`]/[`Modifiers`]/[`KeyChord`] 与按键分发。优先级从高到低：
//!   输入法消费的键（[`ImeDisposition::Consumed`]）→ 最顶层浮层/模态的局部键（Esc 关闭、非模态浮层 Tab
//!   离开）→ Tab/Shift+Tab 焦点导航 → 当前焦点控件本地键（roving 移动/typeahead、Enter/Space 激活、
//!   文本输入编辑键、滚动上下文导航键）→ 最近的祖先键盘作用域（[`KeyDispatcher`] 的上下文栈）→
//!   全局快捷键。已被消费的键不再冒泡；模态打开时后台上下文与全局快捷键失效（只剩顶层模态作用域链内的
//!   作用域快捷键）；重复键（`repeat`）不重复触发激活或破坏性命令；未消费的键原样返回给调用方作默认动作。
//!   快捷键注册按 `(作用域, 键组合)` 去重，同作用域冲突在注册时返回 [`ShortcutConflict`] 且冲突组合在分发时
//!   不执行任何动作（不依赖注册顺序）。
//! - [`PointerModel`]：指针状态机。hover 只在有效命中（`accepts_pointer`）目标上存在；pressed 与 hover 独立；
//!   按下进入同一交互事务并取得指针捕获（[`PointerCapture`]），离开控件/窗口仍把 move/up 送给原目标；
//!   release/cancel 释放捕获；捕获丢失按取消处理、不补发激活；按钮/可激活项只在目标内释放且未开始拖拽时
//!   激活，拖出释放取消；拖拽型目标（SplitPane 分隔条、滚动条 thumb 等，`draggable`）超过阈值后产生
//!   DragStart/DragMove/DragEnd；disabled 目标不接收指针（`accepts_pointer=false` 的命中被忽略）。命中本身由
//!   运行时用 [`Box::hit_test`](crate::box_model::LaidOutBox::hit_test) 在最终布局矩形与有效裁剪上解析后
//!   以 [`PointerHit`] 传入，本模型不再另算宽松/紧缩盒：圆角不缩命中、阴影/焦点环不参与命中。
//!
//! # 与其它子系统的接口约定
//!
//! - **状态层**：`FocusChange` 映射到状态层焦点事件（`cause == Pointer` → 指针来源、其余 → 键盘/辅助技术来源；
//!   `focus_visible` 即 focus-visible）；`PointerOutcome.events` 的 `HoverEnter/HoverLeave/Press/Release/
//!   CancelInteraction/Activate` 分别映射到 hover/pressed/激活状态；`invalidate_target`（禁用/卸载）对应
//!   状态层的 `SetDisabled`/`Unmount`。本模型只给结果值，不直接改状态层或发消息。
//! - **语义层**：[`FocusModel::snapshot`] 给出 `focused`、`focus_visible`、`caret_visible`、`modal` 与 `inert`
//!   目标清单，运行时据此设置语义节点的 focused 状态、模态标记与 inert 根；语义动作（Invoke/Select/Focus/
//!   Dismiss 等）必须走与本模块相同的激活/焦点命令路径，不另起一套逻辑。
//! - **动效层**：焦点环即时呈现，不做跨控件滑动或延迟（[motion.md](../../../docs/design/liyunian-gelv/motion.md)）；
//!   本模块不持有过渡，`focus_visible` 一变即成立。
//! - **文本输入**：焦点目标是 `FocusRole::TextInput` 时，编辑/导航键在控件本地层被识别为
//!   [`KeyCommand::TextInput`]（含字符、空格、退格/删除、方向键、Home/End、PageUp/PageDown 与主修饰键
//!   A/C/V/X/Z/Y），由后续 `TextInput` 接线把 [`KeyEvent`] 映射为编辑命令；IME 组字时先问输入法：
//!   `ImeDisposition::Consumed` 立即结束分发，`Composing` 表示输入法未消费该键、继续正常分发。
//! - **滚动**：焦点目标声明 `scrollable(true)`（可滚动容器/列表）时，方向键、Home/End、PageUp/PageDown
//!   由该控件优先消费并返回 [`KeyCommand::Scroll`]（[`ScrollCommand`]），不落到祖先/全局；滚动滚入视野由
//!   滚动子系统按焦点/活动项变化调用，不在本模型内。
//! - **运行时**：`KeyCommand` 与 `PointerOutcome` 的 `Activate`/`RovingSelect`/`RovingConfirm`/`DismissOverlay`/
//!   `Shortcut`/`FocusRequest` 是运行时映射到组件回调/消息的唯一入口；同一用户动作只产生一条命令；键盘、
//!   指针与语义动作共用这些命令。
//!
//! # 示例
//!
//! ```
//! use gelv_ui::focus::{FocusCause, FocusModel, FocusTarget, KeyEvent, KeyDispatcher, Key, KeyEnvironment, TabDirection};
//!
//! let mut focus = FocusModel::new();
//! focus.register_target(FocusTarget::new("save").role(gelv_ui::focus::FocusRole::Button));
//! focus.register_target(FocusTarget::new("cancel").role(gelv_ui::focus::FocusRole::Button));
//! focus.focus(&"save".into(), FocusCause::Keyboard).unwrap();
//! let change = focus.move_focus(TabDirection::Forward, FocusCause::Keyboard);
//! assert_eq!(focus.focused().map(|id| id.as_str()), Some("cancel"));
//! assert!(change.is_some());
//! let mut keys = KeyDispatcher::new();
//! let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &KeyEnvironment::default());
//! assert_eq!(outcome.command, Some(gelv_ui::focus::KeyCommand::Activate { target: "cancel".into(), key: gelv_ui::focus::ActivationKey::Enter }));
//! ```
#![allow(
    clippy::too_many_lines,
    clippy::module_name_repetitions,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::struct_excessive_bools,
    clippy::similar_names,
    clippy::doc_markdown,
    // 本模块用逐条展开的 if/if-let 与 match 把设计规则（回退链、分发优先级、指针事务）直接写出来，
    // 不改成 let-chain/`?`/合并分支的机械折叠，也不为 clone 风格做微调：可读性与可审查性优先。
    clippy::collapsible_if,
    clippy::question_mark,
    clippy::manual_contains,
    clippy::map_unwrap_or,
    clippy::match_same_arms,
    clippy::option_as_ref_cloned,
    clippy::semicolon_if_nothing_returned,
    clippy::assigning_clones,
    clippy::assert_is_empty
)]

use std::collections::BTreeMap;

use std::fmt;

use std::time::Duration;

use crate::geometry::Point;

/// 在一个作用域里解析快捷键：冲突或无匹配 → None/冲突结果；重复按键不重复执行动作（仍消费该组合）。
fn resolve_shortcut(
    registry: &ShortcutRegistry,
    scope: &ShortcutScope,
    event: KeyEvent,
    chord: KeyChord,
) -> Option<KeyOutcome> {
    let actions = registry.actions(scope, chord)?;
    let source = if matches!(scope, ShortcutScope::Global) {
        KeySource::Global
    } else {
        KeySource::Scope
    };
    if actions.len() > 1 {
        return Some(KeyOutcome {
            event,
            consumed: true,
            source: Some(KeySource::Conflict),
            command: None,
            focus_change: None,
        });
    }
    let action = actions[0].clone();
    let command = if event.repeat {
        None
    } else {
        Some(KeyCommand::Shortcut {
            scope: scope.clone(),
            action,
        })
    };
    Some(KeyOutcome {
        event,
        consumed: true,
        source: Some(source),
        command,
        focus_change: None,
    })
}

/// 方向键按 roving 轴映射到步进（Both：Up/Left 上一个、Down/Right 下一个）。
fn roving_step_for_key(axis: RovingAxis, key: Key) -> Option<RovingStep> {
    match (axis, key) {
        (RovingAxis::Vertical | RovingAxis::Both, Key::ArrowUp) => Some(RovingStep::Previous),
        (RovingAxis::Vertical | RovingAxis::Both, Key::ArrowDown) => Some(RovingStep::Next),
        (RovingAxis::Horizontal | RovingAxis::Both, Key::ArrowLeft) => Some(RovingStep::Previous),
        (RovingAxis::Horizontal | RovingAxis::Both, Key::ArrowRight) => Some(RovingStep::Next),
        _ => None,
    }
}

/// 该键是否是文本输入的编辑/导航键（Tab、Escape 不在此列：Tab 走焦点顺序，Esc 走浮层/快捷键）。
fn is_text_editing_key(event: KeyEvent) -> bool {
    let modifiers = event.modifiers;
    if !modifiers.primary() && !modifiers.alt() {
        match event.key {
            Key::Character(_)
            | Key::Space
            | Key::Backspace
            | Key::Delete
            | Key::Enter
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown => return true,
            Key::Tab | Key::Escape => {}
        }
    }
    if modifiers.primary() && !modifiers.alt() {
        match event.key {
            Key::Character(character) => {
                return matches!(
                    character.to_ascii_lowercase(),
                    'a' | 'c' | 'v' | 'x' | 'z' | 'y'
                );
            }
            Key::Backspace
            | Key::Delete
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End => return true,
            _ => {}
        }
    }
    false
}

/// 导航键到滚动命令的映射（滚动上下文里由焦点控件优先消费）。
fn scroll_command_for(key: Key) -> Option<ScrollCommand> {
    match key {
        Key::ArrowUp => Some(ScrollCommand::LineUp),
        Key::ArrowDown => Some(ScrollCommand::LineDown),
        Key::ArrowLeft => Some(ScrollCommand::LineLeft),
        Key::ArrowRight => Some(ScrollCommand::LineRight),
        Key::PageUp => Some(ScrollCommand::PageUp),
        Key::PageDown => Some(ScrollCommand::PageDown),
        Key::Home => Some(ScrollCommand::Home),
        Key::End => Some(ScrollCommand::End),
        _ => None,
    }
}

/// typeahead 查找：返回应在的成员下标（忽略大小写前缀匹配、跳过标签开头空白；规则见 listbox.md §5）。
fn typeahead_match(
    labels: &[(&FocusId, &str)],
    current: Option<usize>,
    buffer: &str,
) -> Option<usize> {
    let texts: Vec<&str> = labels.iter().map(|(_, label)| *label).collect();
    typeahead_match_labels(&texts, current, buffer)
}

/// 当前按压事务的内部记录（按下时的命中属性在事务期间保持不变）。
#[derive(Clone, Debug)]
struct PointerTransaction {
    pub(super) target: PointerTargetId,
    pub(super) button: PointerButton,
    pub(super) origin: Point,
    pub(super) draggable: bool,
    pub(super) activation: bool,
}

/// 过滤无效命中：`accepts_pointer=false` 或样式为 Disabled 的命中按未命中处理（disabled 不可命中）。
fn valid_hit(hit: Option<PointerHit>) -> Option<PointerHit> {
    hit.filter(|h| h.accepts_pointer && h.style != PointerStyle::Disabled)
}

mod focus_id;
mod focus_model;
mod key_phase;
mod typeahead_match_labels;
pub use focus_id::ActionId;
pub use focus_id::FocusCause;
pub use focus_id::FocusChange;
pub use focus_id::FocusError;
pub use focus_id::FocusId;
pub use focus_id::FocusModel;
pub use focus_id::FocusReason;
pub use focus_id::FocusRole;
pub use focus_id::FocusScope;
pub use focus_id::FocusSnapshot;
pub use focus_id::FocusTarget;
pub use focus_id::PointerTargetId;
pub use focus_id::RovingActivation;
pub use focus_id::RovingAxis;
pub use focus_id::RovingFocus;
pub use focus_id::RovingStep;
pub use focus_id::ScopeId;
pub use focus_id::TabDirection;
pub use focus_model::Key;
pub use focus_model::Modifiers;
pub use key_phase::ActivationKey;
pub use key_phase::ExpandStep;
pub use key_phase::ImeDisposition;
pub use key_phase::KeyChord;
pub use key_phase::KeyCommand;
pub use key_phase::KeyDispatcher;
pub use key_phase::KeyEnvironment;
pub use key_phase::KeyEvent;
pub use key_phase::KeyOutcome;
pub use key_phase::KeyPhase;
pub use key_phase::KeySource;
pub use key_phase::ScrollCommand;
pub use key_phase::ShortcutConflict;
pub use key_phase::ShortcutRegistry;
pub use key_phase::ShortcutScope;
pub use key_phase::TYPEAHEAD_WINDOW;
#[allow(unused_imports)]
pub(crate) use key_phase::TypeaheadBuffer;
pub use typeahead_match_labels::DRAG_THRESHOLD_DEFAULT;
pub use typeahead_match_labels::DragState;
pub use typeahead_match_labels::PointerButton;
pub use typeahead_match_labels::PointerCapture;
pub use typeahead_match_labels::PointerEvent;
pub use typeahead_match_labels::PointerEventOut;
pub use typeahead_match_labels::PointerHit;
pub use typeahead_match_labels::PointerModel;
pub use typeahead_match_labels::PointerOptions;
pub use typeahead_match_labels::PointerOutcome;
pub use typeahead_match_labels::PointerStyle;
#[allow(unused_imports)]
pub(crate) use typeahead_match_labels::typeahead_match_labels;
