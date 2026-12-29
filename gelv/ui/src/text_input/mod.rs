//! 文本输入编辑内核：纯逻辑的文本缓冲、选区、编辑命令、撤销重做、事务与输入法会话状态。
//!
//! 本模块是 TextField、TextArea 及任何可编辑文本表面共享的编辑内核（text-input.md）。内核部分不依赖
//! GPUI、不调用操作系统剪贴板、不接收窗口或输入法事件、不做绘制；键盘/指针/IME 事件到命令的映射、
//! 共享句柄 [`TextInputState`]、[`TextInput`] 原语与几何/语义接线由本模块后半与 crate 私有
//! `text_input_wiring` 承担（运行时的系统剪贴板/IME/绘制接线仍由 adapter 与 `m4-text-wiring` 完成）。
//!
//! # 位置单位
//!
//! 所有公开位置（选区端点、光标、组合区间、preedit 光标）都是 UTF-8 字节偏移，并且对用户可见的
//! 位置都落在 extended grapheme cluster（Unicode UAX #29，由 `unicode-segmentation` 计算）边界上。
//! 状态在接收偏移时会夹到文本范围并吸附到最近的 grapheme 边界；移动、删除、复制、粘贴不会拆开
//! 组合音标、emoji ZWJ 序列或键帽序列。文本以 LF 规范化换行。
//!
//! # 历史与事务
//!
//! 任何文本改变都经过事务式编辑并遵守一套撤销规则：连续键入在光标不移动、未跨行且停顿小于
//! [`UNDO_MERGE_INTERVAL`] 时合并为一个撤销组；粘贴、替换选区、删除选区、换行与输入法一次提交
//! 各自成组；新编辑清空重做栈。显式 [`TextInputModel::begin_transaction`] /
//! [`TextInputModel::commit_transaction`] / [`TextInputModel::abort_transaction`] 可把多条命令合并成
//! 一个原子组：提交时只生成一个撤销组，放弃时把文本、选区、组合状态、历史与合并状态恢复到开始前。
//!
//! # 输入法（IME）
//!
//! 组字（preedit）不写入已提交缓冲区，不改变版本号、文本或撤销历史；[`Composition`] 记录 preedit、
//! preedit 内的光标和已提交缓冲区中将被替换的区间。提交时把 preedit 作为一次整体编辑写入（一个撤销
//! 组、一次文本改变）；取消时丢弃 preedit。组字期间的选区/光标操作与移动命令会先提交当前组字，再从
//! 提交后的位置执行；插入、删除、粘贴、剪切、复制、撤销、重做在组字期间被忽略，由接线层先把 IME
//! 事件交给本模块的提交/取消或继续让输入法消费。失去焦点时由接线层选择提交或取消（[`TextInputModel::blur`]）。
//!
//! # 命名
//!
//! 本模块的纯值内核类型是 [`TextInputModel`]（`&mut self` 值语义）；父层/组件持有的是共享句柄
//! [`TextInputState`]（`Clone`、`&self`、内部可变，包装一个 `TextInputModel`；一个缓冲区同一时间只有一个所有者），
//! 由 [`TextInput`] 原语绑定并配合 crate 私有 `text_input_wiring` 驱动编辑、IME、指针、几何与语义。
//!
//! # 结果与版本号
//!
//! 每个命令或编辑方法返回 [`EditOutcome`]：`text_changed` 只在已提交文本改变时为真（对应
//! on_change 的条件），`selection_changed` 对应选区/光标变化，`composition_changed` 对应需要重绘的
//! preedit 变化，`clipboard` 携带复制/剪切的纯文本数据。[`TextInputModel::version`] 是单调递增的
//! 文本版本号，`selection_version` 单独跟踪选区变化；preedit 更新不改变两者。事务中的命令各自返回其
//! 净变化，接线层应在提交或放弃事务后决定是否发 on_change，避免对已放弃的中间编辑发事件。
//!
//! # 尚未由内核承担的部分
//!
//! 视觉行（软换行）的上下移动与“目标列”保持、指针坐标到文本偏移的映射、IME 候选框定位、自动滚动、
//! 剪贴板 IPC 与按键映射由接线层（本模块后半的 `TextInputState`/`TextInput` 与 crate 私有 `text_input_wiring`）
//! 基于排版层的行盒/簇度量实现；内核提供已归一化的偏移接口 [`TextInputModel::set_caret`] 与
//! [`TextInputModel::set_selection`]，以及逻辑行首尾与文档首尾的移动命令。

use std::any::Any;

use std::collections::VecDeque;

use std::ops::Range;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use unicode_segmentation::UnicodeSegmentation;

use crate::element::{Element, ElementNode};
use crate::interaction::SemanticAttrs;

use crate::semantics::SemanticId;

use crate::text_input_wiring::{DisplayComposition, TextInputDisplay};
use crate::typography::{TextRole, TextTone};

/// 一次编辑的文本与选区快照，撤销组记录 before/after 两份。
#[derive(Clone, Debug)]
struct TextSnapshot {
    pub(super) text: String,
    pub(super) selection: Selection,
}

/// 一个撤销/重做组：从 before 到 after 的一次可逆文本变化。
#[derive(Clone, Debug)]
struct UndoGroup {
    pub(super) before: TextSnapshot,
    pub(super) after: TextSnapshot,
}

/// 最近一次可合并连续键入的终点与时间。
#[derive(Clone, Debug)]
struct LastTypingEdit {
    pub(super) at: Duration,
    pub(super) caret: usize,
}

/// 显式事务开始前的状态快照；放弃时整体恢复。
#[derive(Clone, Debug)]
struct TransactionSnapshot {
    pub(super) text: String,
    pub(super) selection: Selection,
    pub(super) undo: VecDeque<UndoGroup>,
    pub(super) redo: VecDeque<UndoGroup>,
    pub(super) composition: Option<Composition>,
    pub(super) last_edit: Option<LastTypingEdit>,
}

/// 编辑类型：只有光标处的连续键入插入可参与撤销合并。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    TypingInsert,
    Other,
}

/// 单次操作累计的结果标志；命令结束时打包成 [`EditOutcome`]。
#[derive(Debug, Default)]
struct OutcomeTracker {
    pub(super) text_changed: bool,
    pub(super) selection_changed: bool,
    pub(super) composition_changed: bool,
    pub(super) clipboard: Option<String>,
}

/// 把输入文本规范化为当前会话接受的形式。
///
/// 换行统一为 LF（CRLF 与单独 CR 都变成 LF）；单行会话再把 LF 与制表符转成空格。
fn prepare_input(text: &str, multiline: bool) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let ch = if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            '\n'
        } else {
            ch
        };
        if multiline {
            normalized.push(ch);
        } else if ch == '\n' || ch == '\t' {
            normalized.push(' ');
        } else {
            normalized.push(ch);
        }
    }
    normalized
}

/// 文本的所有 grapheme 边界（UTF-8 字节偏移）：0、每个 extended grapheme cluster 的终点，
/// 最后一个元素总是文本长度；空串返回 `[0]`。
fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut boundaries = vec![0usize];
    for (index, grapheme) in text.grapheme_indices(true) {
        boundaries.push(index + grapheme.len());
    }
    boundaries
}

/// 把任意字节偏移夹到文本范围并吸附到最近的 grapheme 边界；距离相同时取较早的边界。
fn normalize_offset_in(text: &str, offset: usize) -> usize {
    if text.is_empty() {
        return 0;
    }
    let offset = offset.min(text.len());
    let mut best = 0usize;
    let mut best_distance = usize::MAX;
    for (index, grapheme) in text.grapheme_indices(true) {
        for boundary in [index, index + grapheme.len()] {
            let distance = boundary.abs_diff(offset);
            if distance < best_distance || (distance == best_distance && boundary < best) {
                best = boundary;
                best_distance = distance;
            }
        }
    }
    best
}

/// 给定偏移之前最近的 grapheme 边界；在文本开头时为 `None`。
fn previous_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    grapheme_boundaries(text)
        .into_iter()
        .filter(|boundary| *boundary < offset)
        .max()
}

/// 给定偏移之后最近的 grapheme 边界；在文本末尾时为 `None`。
fn next_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    grapheme_boundaries(text)
        .into_iter()
        .find(|boundary| *boundary > offset)
}

/// 文本的全部 Unicode 词边界（UAX #29 `split_word_bounds`），吸附到 grapheme 边界后排序去重。
///
/// 始终包含 0 与文本长度。
fn word_boundaries(text: &str) -> Vec<usize> {
    let mut boundaries = vec![0usize];
    let mut offset = 0usize;
    for segment in text.split_word_bounds() {
        offset += segment.len();
        boundaries.push(normalize_offset_in(text, offset));
    }
    boundaries.push(text.len());
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

/// 当前逻辑行（以 LF 分隔）的行首字节偏移。
fn line_start(text: &str, offset: usize) -> usize {
    match text[..offset].rfind('\n') {
        Some(index) => index + 1,
        None => 0,
    }
}

/// 当前逻辑行的行尾字节偏移（下一个 LF 之前，或文本末尾）。
fn line_end(text: &str, offset: usize) -> usize {
    match text[offset..].find('\n') {
        Some(index) => offset + index,
        None => text.len(),
    }
}

/// 从一个（已归一化的）偏移按目标计算新偏移。
fn motion_target(text: &str, motion: Motion, offset: usize) -> usize {
    match motion {
        Motion::PrevGrapheme => previous_grapheme_boundary(text, offset).unwrap_or(0),
        Motion::NextGrapheme => next_grapheme_boundary(text, offset).unwrap_or(text.len()),
        Motion::PrevWord => word_boundaries(text)
            .into_iter()
            .filter(|boundary| *boundary < offset)
            .max()
            .unwrap_or(0),
        Motion::NextWord => word_boundaries(text)
            .into_iter()
            .find(|boundary| *boundary > offset)
            .unwrap_or(text.len()),
        Motion::LineStart => line_start(text, offset),
        Motion::LineEnd => line_end(text, offset),
        Motion::DocumentStart => 0,
        Motion::DocumentEnd => text.len(),
    }
}

/// 句柄内部的共享状态：编辑内核与当前绑定者（缓冲区身份/绑定诊断）。
#[allow(dead_code)] // binding 由 crate 内绑定检查读写，运行时接线（m4-text-wiring）接入前暂无生产调用点。
struct TextInputStateInner {
    pub(super) model: TextInputModel,
    // 当前绑定的输入控件标识（运行时分配的稳定标识）；None 表示未绑定。
    pub(super) binding: Option<u64>,
}

impl<M: Clone + 'static> From<TextInput<M>> for Element<M> {
    /// 把输入原语转成元素树节点；运行时通过节点读取句柄、属性与回调消息并驱动接线。
    fn from(input: TextInput<M>) -> Self {
        Element::from_node(TextInputNode {
            state: input.state,
            text_role: input.text_role,
            tone: input.tone,
            placeholder: input.placeholder,
            disabled: input.disabled,
            read_only: input.read_only,
            invalid: input.invalid,
            required: input.required,
            min_rows: input.min_rows,
            max_rows: input.max_rows,
            on_change: input.on_change,
            on_submit: input.on_submit,
            on_focus: input.on_focus,
            on_blur: input.on_blur,
            attrs: input.attrs,
        })
    }
}

mod text_input;
mod text_input_model;
mod undo_merge_interval;
pub use text_input::TextInput;
#[allow(unused_imports)]
pub(crate) use text_input::TextInputNode;
pub use text_input_model::TextInputState;
pub use undo_merge_interval::Composition;
pub use undo_merge_interval::DEFAULT_UNDO_LIMIT;
pub use undo_merge_interval::EditCommand;
pub use undo_merge_interval::EditOutcome;
pub use undo_merge_interval::Motion;
pub use undo_merge_interval::Selection;
pub use undo_merge_interval::TextInputModel;
pub use undo_merge_interval::UNDO_MERGE_INTERVAL;
