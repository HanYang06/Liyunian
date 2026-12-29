//! 文本输入接线（crate 私有）：把焦点层的键盘事件、输入法事件、指针与排版几何接到
//! [`TextInputState`](crate::text_input::TextInputState) 的编辑内核，给出运行时/适配层要用的纯逻辑结果。
//!
//! 设计依据：[text-input.md](../../../docs/design/liyunian-gelv/text-input.md)、
//! [component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §3.3、§6.7 与
//! [component-api.md](../../../docs/design/liyunian-gelv/component-api.md) §4。
//!
//! 本模块只做平台无关的「事件 → 编辑/选区/几何/消息条件」：
//!
//! - **键盘**：`focus::KeyCommand::TextInput(KeyEvent)` 的键位映射（与 `focus.rs` 的文本输入编辑键集合一致：
//!   字符、Space、退格/删除、方向键、Home/End、PageUp/PageDown，以及主修饰键 A/C/V/X/Z/Y/Backspace/Delete/方向键/Home/End）、
//!   只读/禁用规则、单行 Enter 提交与多行换行、剪贴板（[`Clipboard`] 抽象）、撤销/重做与垂直移动的目标列；
//! - **输入法**：组字开始/更新/提交/取消/失焦（统一规则：失焦提交 preedit 并清理会话；只读时不接受组字）；
//! - **指针**：按下置光标、拖动扩展选区、Shift+点击扩展；点击空白到最近 grapheme 边界（内容坐标 dp → 字节偏移）；
//! - **几何**：用排版 `TextLayout` 与同一 `MeasureShaper` 快照算每簇推进宽度，给出光标矩形、选区逐行矩形、
//!   preedit 下划线范围、IME 候选锚点与最小必要滚入量；
//! - **语义**：textbox 描述（角色、值、选区、只读/禁用/无效、SetValue 是否可用）与 SetValue 的应用。
//!
//! **不在这里做的**：GPUI 的键盘/IME/剪贴板事件接入、光标/选区/preedit 绘制、运行时命令分发与焦点路由、
//! 真实中文输入法人工验收（属于 `m4-text-wiring` 接线任务与 adapter/runtime）。本模块不读系统时间（时钟由
//! [`TextInputHost::now`] 注入）、不读主题/文件（布局几何由 [`TextInputHost::geometry`] 给出）、不持有窗口或全局状态。
//!
//! # 与运行时/适配层的接口
//!
//! - 运行时每个已挂载输入控件持有一个 [`TextInputController`]（短暂状态：垂直目标列、拖动锚点）与一个
//!   实现 [`TextInputHost`] 的宿主：`geometry` 用当帧排版快照（[`TextInputGeometry::layout_with`] 或
//!   [`TextInputGeometry::new`]，真实塑形留痕 `adapter::text::RecordedShaper` 作为 `MeasureShaper`）、`now` 用注入时钟、
//!   `clipboard` 接适配层系统剪贴板、`viewport`/`page_lines` 给出可见内容视口与翻页行数。
//! - 焦点层把 `KeyCommand::TextInput(event)` 交给 [`apply_key`]；输入法事件交给 [`apply_ime`]；指针按下/移动/抬起
//!   交给 [`pointer_down`]/[`pointer_move`]/[`pointer_up`]；语义 SetValue 交给 [`apply_set_value`]。
//! - 每个操作返回 [`TextInputApply`]：`consumed`（是否消费）、`text_changed`（→ on_change 一次）、`submitted`
//!   （→ on_submit 一次）、`selection_changed`/`composition_changed`（重绘）、`needs_relayout`（文本或 preedit 变了，
//!   重新取排版几何）、`clipboard_written`（复制/剪切写了剪贴板）、`scrolled`（光标被最小必要滚入：直接调用
//!   `scroll::ScrollState::scroll_rect_into_view`，偏移是否改变）。
//! - 光标/选区/预编辑的绘制几何由 [`caret_geometry`]、[`selection_geometry`]、[`composition_geometry`] 给出；
//!   像素取整与颜色 token 由绘制层负责。

// 接线层还没有生产调用点：运行时（ViewHost / m4-text-wiring）与适配层接线在后续任务接入；
// 在那之前由模块统一放行 dead_code（与 color.rs / state.rs 同一约定），接入后移除。
#![allow(dead_code)]

use std::time::Duration;

use crate::focus::{Key, KeyEvent, KeyPhase};
use crate::geometry::{Point, Rect};

use crate::scroll::ScrollState;

use crate::semantics::{Action, Role};
use crate::text_input::{EditCommand, EditOutcome, Selection, TextInputState};

use crate::theme::Theme;

use crate::typography::{
    FontCatalog, MeasureShaper, ShapeRequest, ShapeResult, Shaper, TextLayout, TextLayoutRequest,
    TypographyError, layout_text, segment_text,
};

/// 一个可视行的几何：来源区间、行盒与逐簇推进（含省略号簇）。
#[derive(Clone, Debug)]
struct LineGeometry {
    pub(super) source_start: usize,
    pub(super) source_end: usize,
    pub(super) top: f64,
    pub(super) height: f64,
    pub(super) baseline: f64,
    pub(super) offset_x: f64,
    pub(super) width: f64,
    pub(super) clusters: Vec<ClusterGeometry>,
    pub(super) ellipsized: bool,
}

/// 一个显示簇的几何：原文区间（省略号簇为行尾锚点）、x 与推进宽度。
#[derive(Clone, Debug)]
struct ClusterGeometry {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) x: f64,
    pub(super) width: f64,
    pub(super) ellipsis: bool,
}

/// 一次操作累计的编辑标志（合并多个内核结果；剪贴板单独处理）。
// 累计的变化标志（与 TextInputApply 对应）。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    pub(super) text_changed: bool,
    pub(super) selection_changed: bool,
    pub(super) composition_changed: bool,
    pub(super) submitted: bool,
}

impl Flags {
    /// 合并一个内核结果的变化标志。
    pub(super) fn merge(&mut self, outcome: &EditOutcome) {
        self.text_changed |= outcome.text_changed();
        self.selection_changed |= outcome.selection_changed();
        self.composition_changed |= outcome.composition_changed();
    }
}

/// 把累计标志整理成 [`TextInputApply`]，并在内容/选区变化后让光标最小必要滚入。
///
/// 滚入直接调用 `ScrollState::scroll_rect_into_view(caret_rect)`：宿主给出滚动句柄时按其滚动轴
/// 只滚刚好露出的量；单行输入用水平轴、多行用纵轴（由宿主配置）。`geometry` 可能因重排/滚入被多次调用。
fn complete(
    state: &TextInputState,
    host: &mut dyn TextInputHost,
    consumed: bool,
    flags: Flags,
    clipboard_written: bool,
) -> TextInputApply {
    let needs_relayout = flags.text_changed || flags.composition_changed;
    let mut apply = TextInputApply {
        consumed,
        submitted: flags.submitted,
        text_changed: flags.text_changed,
        selection_changed: flags.selection_changed,
        composition_changed: flags.composition_changed,
        needs_relayout,
        clipboard_written,
        scrolled: false,
    };
    if consumed && (needs_relayout || flags.selection_changed) {
        let display = state.display();
        if let Some(geometry) = host.geometry(&display.text) {
            let caret = geometry.caret(display.caret);
            if let Some(scroll) = host.scroll_state() {
                apply.scrolled = scroll.scroll_rect_into_view(caret.rect());
            }
        }
    }
    apply
}

/// 若在组字，结束组字会话（只读时取消、否则确认 preedit），返回合并的变化标志。
///
/// 用于需要布局的移动（上下行/Home/End/段落/指针）：组字中的这些操作先把 preedit 落到缓冲区，
/// 再由调用方用确认后的显示快照重新取几何；只读控件不接受组字，防御性地丢弃。
fn settle_composition(state: &TextInputState, read_only: bool) -> Flags {
    state.with_model(|model| {
        let mut flags = Flags::default();
        if model.is_composing() {
            let outcome = if read_only {
                model.cancel_composition()
            } else {
                model.commit_composition()
            };
            flags.merge(&outcome);
        }
        flags
    })
}

/// 直接应用内核编辑/移动命令（只读过滤、剪贴板写入、目标列清空）。
fn apply_edit(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    command: EditCommand,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let read_only = attributes.read_only;
    let modifies = matches!(
        command,
        EditCommand::InsertText(_)
            | EditCommand::InsertNewline
            | EditCommand::Backspace
            | EditCommand::Delete
            | EditCommand::BackspaceWord
            | EditCommand::DeleteWord
            | EditCommand::Paste(_)
            | EditCommand::Cut
            | EditCommand::Undo
            | EditCommand::Redo
    );
    let now = host.now();
    let (flags, clipboard) = state.with_model(|model| {
        let mut flags = Flags::default();
        // 只读控件不接受组字提交：防御性地丢弃活动 preedit，再按只读规则处理移动/复制。
        if read_only && model.is_composing() {
            flags.merge(&model.cancel_composition());
        }
        let mut clipboard: Option<String> = None;
        if !(read_only && modifies) {
            let outcome = model.apply(command, now);
            flags.merge(&outcome);
            clipboard = outcome.clipboard().map(str::to_owned);
        }
        (flags, clipboard)
    });
    let clipboard_written = if let Some(text) = &clipboard {
        host.clipboard().write_text(text);
        true
    } else {
        false
    };
    controller.goal_x = None;
    complete(state, host, true, flags, clipboard_written)
}

/// Enter：组字中确认组字；单行提交（不插入换行，只读也可提交）；多行插入换行（只读拒绝）。
fn apply_enter(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let multiline = state.is_multiline();
    let read_only = attributes.read_only;
    let now = host.now();
    let flags = state.with_model(|model| {
        let mut flags = Flags::default();
        if read_only && model.is_composing() {
            flags.merge(&model.cancel_composition());
        }
        if model.is_composing() {
            // 组字中 Enter：确认组字（只确认这一次，不提交表单、不插入换行；下一次 Enter 才按单/多行规则）。
            flags.merge(&model.commit_composition());
            return flags;
        }
        if multiline {
            if !read_only {
                flags.merge(&model.apply(EditCommand::InsertNewline, now));
            }
        } else {
            flags.submitted = true;
        }
        flags
    });
    controller.goal_x = None;
    complete(state, host, true, flags, false)
}

/// 上下行/翻页：组字先确认；按布局行盒垂直移动并保持目标列（上下到边界不动）。
fn move_vertically(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    delta_lines: isize,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let (target, goal) = geometry.move_vertical(display.caret, delta_lines, controller.goal_x);
    controller.goal_x = Some(goal);
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// Home/End：组字先确认；到当前可视行的行首/行尾（不是逻辑段落边界）。
fn move_to_line_edge(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    end: bool,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let line = geometry.line_of(display.caret);
    let target = geometry.line_edge(line, end);
    controller.goal_x = None;
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// 主修饰键 + 上/下：组字先确认；按 LF 分隔的逻辑段落跳到上一段/下一段的开头（文首/文末为界）。
fn jump_paragraph(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    forward: bool,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let target = paragraph_boundary(&display.text, display.caret, forward);
    controller.goal_x = None;
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// 段落边界：LF 分隔的段落开头（`forward = false` 为当前段或上一段开头；`true` 为下一段开头或文末）。
fn paragraph_boundary(text: &str, offset: usize, forward: bool) -> usize {
    let offset = offset.min(text.len());
    if forward {
        match text[offset..].find('\n') {
            Some(relative) => offset + relative + 1,
            None => text.len(),
        }
    } else {
        let before = &text[..offset];
        let trimmed = before.strip_suffix('\n').unwrap_or(before);
        match trimmed.rfind('\n') {
            Some(position) => position + 1,
            None => 0,
        }
    }
}

mod clipboard;
mod pointer_move;
#[allow(unused_imports)]
pub(crate) use clipboard::CaretGeometry;
#[allow(unused_imports)]
pub(crate) use clipboard::Clipboard;
#[allow(unused_imports)]
pub(crate) use clipboard::DisplayComposition;
#[allow(unused_imports)]
pub(crate) use clipboard::ImeEvent;
#[allow(unused_imports)]
pub(crate) use clipboard::KeyIntent;
#[allow(unused_imports)]
pub(crate) use clipboard::MemoryClipboard;
#[allow(unused_imports)]
pub(crate) use clipboard::SelectionRect;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputApply;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputAttributes;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputController;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputDisplay;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputGeometry;
#[allow(unused_imports)]
pub(crate) use clipboard::TextInputHost;
#[allow(unused_imports)]
pub(crate) use clipboard::apply_ime;
#[allow(unused_imports)]
pub(crate) use clipboard::apply_key;
#[allow(unused_imports)]
pub(crate) use clipboard::caret_geometry;
#[allow(unused_imports)]
pub(crate) use clipboard::composition_geometry;
#[allow(unused_imports)]
pub(crate) use clipboard::map_key_event;
#[allow(unused_imports)]
pub(crate) use clipboard::pointer_down;
#[allow(unused_imports)]
pub(crate) use clipboard::selection_geometry;
#[allow(unused_imports)]
pub(crate) use pointer_move::TextInputSemantics;
#[allow(unused_imports)]
pub(crate) use pointer_move::apply_set_value;
#[allow(unused_imports)]
pub(crate) use pointer_move::pointer_move;
#[allow(unused_imports)]
pub(crate) use pointer_move::pointer_up;
#[allow(unused_imports)]
pub(crate) use pointer_move::semantics;
