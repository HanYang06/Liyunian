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

/// 合并连续键入的默认时间间隔：停顿达到该间隔时断开撤销组。
pub const UNDO_MERGE_INTERVAL: Duration = Duration::from_millis(500);

/// 默认的撤销组上限。
pub const DEFAULT_UNDO_LIMIT: usize = 100;

/// 一次选区：`anchor` 是固定端，`focus` 是活动端；两者相等时是插入光标。
///
/// 值本身不校验边界；[`TextInputModel`] 在设置选区时把端点夹到文本范围并吸附到 grapheme 边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    anchor: usize,
    focus: usize,
}

impl Selection {
    /// 用 anchor 与 focus 的字节偏移创建选区值。
    #[must_use]
    pub const fn new(anchor: usize, focus: usize) -> Self {
        Self { anchor, focus }
    }

    /// 选区的固定端偏移。
    #[must_use]
    pub const fn anchor(self) -> usize {
        self.anchor
    }

    /// 选区的活动端偏移（没有选区时就是光标位置）。
    #[must_use]
    pub const fn focus(self) -> usize {
        self.focus
    }

    /// 选择是否为空（anchor 与 focus 相等）。
    #[must_use]
    pub const fn is_collapsed(self) -> bool {
        self.anchor == self.focus
    }

    /// 选区的有序范围（起点较小、终点较大）；没有选区时是空范围。
    #[must_use]
    pub fn range(self) -> Range<usize> {
        let start = self.anchor.min(self.focus);
        let end = self.anchor.max(self.focus);
        start..end
    }
}

/// 选区的移动目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// 移动到前一个 grapheme 边界。
    PrevGrapheme,
    /// 移动到后一个 grapheme 边界。
    NextGrapheme,
    /// 移动到前一个 Unicode 词边界。
    PrevWord,
    /// 移动到后一个 Unicode 词边界。
    NextWord,
    /// 移动到当前逻辑行（以 LF 分隔）的行首。
    LineStart,
    /// 移动到当前逻辑行的行尾（下一个 LF 之前）。
    LineEnd,
    /// 移动到文本开头。
    DocumentStart,
    /// 移动到文本结尾。
    DocumentEnd,
}

/// 编辑内核可以执行的纯数据命令。
///
/// 命令不接触平台；剪贴板数据通过 [`EditOutcome::clipboard`] 返回，由接线层写入系统剪贴板后再以
/// [`EditCommand::Paste`] 送回。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditCommand {
    /// 在选区（或光标）处插入文本；连续键入可合并撤销组。
    InsertText(String),
    /// 插入一个段落换行（LF）；单行状态与组字期间不生效。
    InsertNewline,
    /// 有选区时删除选区，否则删除光标前一个 grapheme。
    Backspace,
    /// 有选区时删除选区，否则删除光标后一个 grapheme。
    Delete,
    /// 有选区时删除选区，否则删除光标前一个 Unicode 词边界区间。
    BackspaceWord,
    /// 有选区时删除选区，否则删除光标后一个 Unicode 词边界区间。
    DeleteWord,
    /// 按指定目标移动光标或扩展/收缩选区。
    Move {
        /// 移动目标。
        motion: Motion,
        /// 是否保持 anchor 不变来扩展或收缩选区。
        extend: bool,
    },
    /// 把选区设为整个文本。
    SelectAll,
    /// 复制选中文本到 [`EditOutcome::clipboard`]，不修改状态。
    Copy,
    /// 剪切选中文本到 [`EditOutcome::clipboard`] 并删除选区。
    Cut,
    /// 用提供的文本替换选区（或插入到光标处），一次独立撤销组。
    Paste(String),
    /// 撤销最近一个撤销组；组字与事务期间不生效。
    Undo,
    /// 重做最近一次撤销；组字与事务期间不生效。
    Redo,
}

/// 命令或编辑方法的结果。
///
/// `text_changed` 对应未来接线层的 on_change 条件；单纯移动光标或更新 preedit 不会把它置真。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditOutcome {
    text_changed: bool,
    selection_changed: bool,
    composition_changed: bool,
    version: u64,
    selection: Selection,
    clipboard: Option<String>,
}

impl EditOutcome {
    /// 已提交文本是否发生改变（on_change 只在它为真时发出）。
    #[must_use]
    pub const fn text_changed(&self) -> bool {
        self.text_changed
    }

    /// 选区或光标是否发生改变（纯选区变化也计入，但不清空重做栈）。
    #[must_use]
    pub const fn selection_changed(&self) -> bool {
        self.selection_changed
    }

    /// 组字会话（preedit、preedit 光标或组合区间）是否发生改变。
    #[must_use]
    pub const fn composition_changed(&self) -> bool {
        self.composition_changed
    }

    /// 命令执行后的已提交文本版本号。
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// 命令执行后的选区。
    #[must_use]
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// 复制或剪切产生的纯文本剪贴板数据；其他命令为 `None`。
    #[must_use]
    pub fn clipboard(&self) -> Option<&str> {
        self.clipboard.as_deref()
    }
}

/// 活动中的输入法组字会话。
///
/// preedit 不进入已提交缓冲区；`range` 是提交时将被替换的已提交文本区间，`caret` 是 preedit
/// 字符串内的字节偏移（grapheme 边界）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    preedit: String,
    caret: usize,
    range: Range<usize>,
}

impl Composition {
    /// 当前 preedit 文本（未提交）。
    #[must_use]
    pub fn preedit(&self) -> &str {
        &self.preedit
    }

    /// preedit 内的光标字节偏移；总是落在 preedit 的 grapheme 边界。
    #[must_use]
    pub const fn caret(&self) -> usize {
        self.caret
    }

    /// 提交时将被替换的已提交文本字节区间；区间端点落在 grapheme 边界。
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}

/// 一个文本输入编辑会话。
///
/// 每个输入控件显式持有一个实例，同一缓冲区只有一个所有者；没有全局“当前输入框”。它包含文本、
/// 选区、版本号、撤销/重做栈、显式事务与输入法组字会话。
#[derive(Debug)]
pub struct TextInputModel {
    text: String,
    selection: Selection,
    version: u64,
    selection_version: u64,
    undo: VecDeque<UndoGroup>,
    redo: VecDeque<UndoGroup>,
    undo_limit: usize,
    multiline: bool,
    composition: Option<Composition>,
    last_edit: Option<LastTypingEdit>,
    transaction: Option<TransactionSnapshot>,
}

impl Default for TextInputModel {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInputModel {
    /// 创建空的多行编辑会话（用于 TextArea），默认撤销上限 [`DEFAULT_UNDO_LIMIT`]。
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(true, DEFAULT_UNDO_LIMIT)
    }

    /// 创建空的单行编辑会话（用于 TextField），默认撤销上限 [`DEFAULT_UNDO_LIMIT`]。
    ///
    /// 单行会话把输入、粘贴与组字提交中的换行与制表符转成空格，插入换行命令不生效。
    #[must_use]
    pub fn single_line() -> Self {
        Self::with_config(false, DEFAULT_UNDO_LIMIT)
    }

    /// 设置撤销组上限并返回自身；`0` 表示不保留撤销历史。
    #[must_use]
    pub fn with_undo_limit(mut self, limit: usize) -> Self {
        self.undo_limit = limit;
        self.trim_history();
        self
    }

    /// 用显式的多行标志与撤销上限构造空会话。
    fn with_config(multiline: bool, undo_limit: usize) -> Self {
        Self {
            text: String::new(),
            selection: Selection::new(0, 0),
            version: 0,
            selection_version: 0,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            undo_limit,
            multiline,
            composition: None,
            last_edit: None,
            transaction: None,
        }
    }

    /// 是否是接受换行的多行会话。
    #[must_use]
    pub const fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// 撤销组上限。
    #[must_use]
    pub const fn undo_limit(&self) -> usize {
        self.undo_limit
    }

    /// 当前撤销栈中的组数。
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// 当前重做栈中的组数。
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// 当前已提交文本（LF 规范化；单行会话不含换行与制表符）。
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 已提交文本的字节长度。
    #[must_use]
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// 已提交文本是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 当前选区（端点总是 grapheme 边界）。
    #[must_use]
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// 当前光标（选区活动端）的字节偏移。
    #[must_use]
    pub const fn caret(&self) -> usize {
        self.selection.focus()
    }

    /// 当前选中的文本；没有选区时为空串。
    #[must_use]
    pub fn selected_text(&self) -> &str {
        let range = self.selection.range();
        &self.text[range]
    }

    /// 已提交文本的单调版本号；文本每改变一次递增。
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// 选区的单调版本号；选区改变一次递增。
    #[must_use]
    pub const fn selection_version(&self) -> u64 {
        self.selection_version
    }

    /// 是否存在活动的输入法组字会话。
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    /// 当前活动的组字会话；没有时为 `None`。
    #[must_use]
    pub fn composition(&self) -> Option<&Composition> {
        self.composition.as_ref()
    }

    /// 是否处于显式事务中。
    #[must_use]
    pub const fn in_transaction(&self) -> bool {
        self.transaction.is_some()
    }

    /// 应用一条纯数据编辑命令并返回结果。
    ///
    /// 组字期间：`Move`、`SelectAll` 与设置选区/光标的命令先提交当前组字再执行；插入、删除、
    /// 粘贴、剪切、复制、撤销与重做被忽略，由接线层先提交或取消组字。事务期间：撤销与重做被忽略，
    /// 文本编辑命令照常修改缓冲，但只在 `commit_transaction` 时形成一个撤销组。
    pub fn apply(&mut self, command: EditCommand, now: Duration) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        match command {
            EditCommand::Move { motion, extend } => {
                self.commit_composition_before_selection(&mut tracker);
                self.move_caret(motion, extend, &mut tracker);
            }
            EditCommand::SelectAll => {
                self.commit_composition_before_selection(&mut tracker);
                let end = self.text.len();
                self.apply_selection(Selection::new(0, end), &mut tracker);
            }
            EditCommand::Copy => {
                if self.composition.is_none() {
                    let range = self.selection.range();
                    if range.start < range.end {
                        tracker.clipboard = Some(self.text[range].to_owned());
                    }
                }
            }
            EditCommand::Cut => {
                if self.composition.is_none() {
                    let range = self.selection.range();
                    if range.start < range.end {
                        tracker.clipboard = Some(self.text[range.clone()].to_owned());
                        self.replace_range(range, "", EditKind::Other, now, &mut tracker);
                    }
                }
            }
            EditCommand::Paste(text) => {
                if self.composition.is_none() {
                    let text = prepare_input(&text, self.multiline);
                    if !text.is_empty() {
                        let range = self.selection.range();
                        self.replace_range(range, &text, EditKind::Other, now, &mut tracker);
                    }
                }
            }
            EditCommand::InsertText(text) => {
                if self.composition.is_none() {
                    self.insert_text(&text, now, &mut tracker);
                }
            }
            EditCommand::InsertNewline => {
                if self.composition.is_none() && self.multiline {
                    let range = self.selection.range();
                    self.replace_range(range, "\n", EditKind::Other, now, &mut tracker);
                }
            }
            EditCommand::Backspace => {
                if self.composition.is_none() {
                    self.delete_backward(false, now, &mut tracker);
                }
            }
            EditCommand::Delete => {
                if self.composition.is_none() {
                    self.delete_forward(false, now, &mut tracker);
                }
            }
            EditCommand::BackspaceWord => {
                if self.composition.is_none() {
                    self.delete_backward(true, now, &mut tracker);
                }
            }
            EditCommand::DeleteWord => {
                if self.composition.is_none() {
                    self.delete_forward(true, now, &mut tracker);
                }
            }
            EditCommand::Undo => {
                if self.composition.is_none() && self.transaction.is_none() {
                    self.undo_step(&mut tracker);
                }
            }
            EditCommand::Redo => {
                if self.composition.is_none() && self.transaction.is_none() {
                    self.redo_step(&mut tracker);
                }
            }
        }
        self.outcome(tracker)
    }

    /// 用原始字节偏移设置选区：两端都夹到文本范围并吸附到最近 grapheme 边界。
    ///
    /// 组字期间先提交当前组字，再在新位置设置选区。
    pub fn set_selection(&mut self, anchor: usize, focus: usize) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        self.commit_composition_before_selection(&mut tracker);
        let anchor = normalize_offset_in(&self.text, anchor);
        let focus = normalize_offset_in(&self.text, focus);
        self.apply_selection(Selection::new(anchor, focus), &mut tracker);
        self.outcome(tracker)
    }

    /// 用原始字节偏移设置折叠光标；等价于把选区两端设为同一归一化偏移。
    ///
    /// 组字期间先提交当前组字，再设置光标。
    pub fn set_caret(&mut self, offset: usize) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        self.commit_composition_before_selection(&mut tracker);
        let focus = normalize_offset_in(&self.text, offset);
        self.apply_selection(Selection::new(focus, focus), &mut tracker);
        self.outcome(tracker)
    }

    /// 开始一个输入法组字会话：组合区间取当前选区范围，preedit 为空。
    ///
    /// 已经开始时不再改变状态。开始组字会断开连续键入的撤销合并。
    pub fn begin_composition(&mut self) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        if self.composition.is_none() {
            let range = self.selection.range();
            self.composition = Some(Composition {
                preedit: String::new(),
                caret: 0,
                range,
            });
            self.last_edit = None;
            tracker.composition_changed = true;
        }
        self.outcome(tracker)
    }

    /// 更新 preedit 与 preedit 内光标；`None` 表示光标在 preedit 末尾。
    ///
    /// preedit 光标是 preedit 字符串的字节偏移，按最近 grapheme 边界归一化。没有活动会话时
    /// 自动以当前选区为组合区间开始一个会话。只改变组字状态，不改文本、选区、版本或历史。
    pub fn update_preedit(
        &mut self,
        preedit: impl Into<String>,
        caret: Option<usize>,
    ) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        let preedit = preedit.into();
        let range = match &self.composition {
            Some(session) => session.range.clone(),
            None => self.selection.range(),
        };
        let caret = caret.map_or(preedit.len(), |offset| {
            normalize_offset_in(&preedit, offset)
        });
        let next = Composition {
            preedit,
            caret,
            range,
        };
        if self.composition.as_ref() != Some(&next) {
            if self.composition.is_none() {
                self.last_edit = None;
            }
            self.composition = Some(next);
            tracker.composition_changed = true;
        }
        self.outcome(tracker)
    }

    /// 提交当前组字：把 preedit 作为一次整体编辑替换组合区间并结束会话。
    ///
    /// preedit 为空时等同取消，不改文本、选区或历史。非空提交生成一个有独立撤销组的编辑，
    /// 文本未改变时不生成撤销组；提交后选区折叠到插入文本末尾并清空组字状态。
    pub fn commit_composition(&mut self) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        self.commit_composition_with(&mut tracker);
        self.outcome(tracker)
    }

    /// 取消当前组字：丢弃 preedit，不改变已提交文本、选区、版本或历史。
    pub fn cancel_composition(&mut self) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        self.cancel_composition_with(&mut tracker);
        self.outcome(tracker)
    }

    /// 失去焦点：按 `commit_preedit` 提交或取消活动组字，并断开连续键入的撤销合并。
    ///
    /// 无论选择提交还是取消，组字会话都会被清理，不留下悬挂 preedit。
    pub fn blur(&mut self, commit_preedit: bool) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        if self.composition.is_some() {
            if commit_preedit {
                self.commit_composition_with(&mut tracker);
            } else {
                self.cancel_composition_with(&mut tracker);
            }
        }
        self.last_edit = None;
        self.outcome(tracker)
    }

    /// 程序初始化替换文本：规范化输入、取消组字、清空撤销/重做历史，光标放到文本末尾。
    ///
    /// 不进入用户历史；事务进行中时不生效。文本不变时不清空选区以外的状态。
    pub fn set_text(&mut self, text: impl AsRef<str>) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        if self.transaction.is_some() {
            return self.outcome(tracker);
        }
        let next_text = prepare_input(text.as_ref(), self.multiline);
        if self.composition.take().is_some() {
            tracker.composition_changed = true;
        }
        if self.text != next_text {
            self.text = next_text;
            self.version += 1;
            tracker.text_changed = true;
        }
        self.undo.clear();
        self.redo.clear();
        let end = self.text.len();
        self.apply_selection(Selection::new(end, end), &mut tracker);
        self.last_edit = None;
        self.outcome(tracker)
    }

    /// 面向用户的程序替换文本：作为一次独立可撤销编辑记录，光标放到文本末尾。
    ///
    /// 取消活动组字而不提交 preedit；文本改变时清空重做栈并生成一个撤销组。事务进行中时不生效。
    pub fn replace_text_with_history(&mut self, text: impl AsRef<str>) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        if self.transaction.is_some() {
            return self.outcome(tracker);
        }
        if self.composition.take().is_some() {
            tracker.composition_changed = true;
        }
        let next_text = prepare_input(text.as_ref(), self.multiline);
        let range = 0..self.text.len();
        self.replace_range(
            range,
            &next_text,
            EditKind::Other,
            Duration::ZERO,
            &mut tracker,
        );
        self.last_edit = None;
        self.outcome(tracker)
    }

    /// 开始一个显式事务并返回是否成功开始；已有事务进行中时返回 `false` 且不嵌套。
    ///
    /// 事务期间的编辑不各自进入撤销栈；提交时把整段净变化记录为一个撤销组，放弃时恢复开始前
    /// 的文本、选区、组字会话、撤销/重做栈与合并状态。
    pub fn begin_transaction(&mut self) -> bool {
        if self.transaction.is_some() {
            return false;
        }
        self.transaction = Some(TransactionSnapshot {
            text: self.text.clone(),
            selection: self.selection,
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            composition: self.composition.clone(),
            last_edit: self.last_edit.clone(),
        });
        self.last_edit = None;
        true
    }

    /// 提交当前显式事务：净文本改变时生成一个撤销组并清空重做栈。
    ///
    /// 没有活动事务时不改变状态。提交后总是断开连续键入的撤销合并。
    pub fn commit_transaction(&mut self) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        let Some(snapshot) = self.transaction.take() else {
            return self.outcome(tracker);
        };
        let text_changed = self.text != snapshot.text;
        let selection_changed = self.selection != snapshot.selection;
        let composition_changed = self.composition != snapshot.composition;
        tracker.text_changed = text_changed;
        tracker.selection_changed = selection_changed;
        tracker.composition_changed = composition_changed;
        if text_changed && self.undo_limit > 0 {
            let before = TextSnapshot {
                text: snapshot.text,
                selection: snapshot.selection,
            };
            let after = TextSnapshot {
                text: self.text.clone(),
                selection: self.selection,
            };
            self.undo.push_back(UndoGroup { before, after });
            while self.undo.len() > self.undo_limit {
                self.undo.pop_front();
            }
        }
        if text_changed {
            self.redo.clear();
        }
        self.last_edit = None;
        self.outcome(tracker)
    }

    /// 放弃当前显式事务：恢复到事务开始前的文本、选区、组字、历史与合并状态。
    ///
    /// 没有活动事务时不改变状态。版本号保持单调；恢复导致文本或选区变化时相应版本号递增。
    pub fn abort_transaction(&mut self) -> EditOutcome {
        let mut tracker = OutcomeTracker::default();
        let Some(snapshot) = self.transaction.take() else {
            return self.outcome(tracker);
        };
        let text_changed = self.text != snapshot.text;
        let selection_changed = self.selection != snapshot.selection;
        let composition_changed = self.composition != snapshot.composition;
        self.text = snapshot.text;
        if text_changed {
            self.version += 1;
            tracker.text_changed = true;
        }
        self.selection = snapshot.selection;
        if selection_changed {
            self.selection_version += 1;
            tracker.selection_changed = true;
        }
        self.undo = snapshot.undo;
        self.redo = snapshot.redo;
        self.composition = snapshot.composition;
        self.last_edit = snapshot.last_edit;
        tracker.composition_changed = composition_changed;
        self.outcome(tracker)
    }

    /// 把跟踪标志与当前版本、选区打包成结果。
    fn outcome(&self, tracker: OutcomeTracker) -> EditOutcome {
        EditOutcome {
            text_changed: tracker.text_changed,
            selection_changed: tracker.selection_changed,
            composition_changed: tracker.composition_changed,
            version: self.version,
            selection: self.selection,
            clipboard: tracker.clipboard,
        }
    }

    /// 把撤销与重做栈裁剪到上限；上限为 0 时清空历史并断开合并。
    fn trim_history(&mut self) {
        if self.undo_limit == 0 {
            self.undo.clear();
            self.redo.clear();
            self.last_edit = None;
            return;
        }
        while self.undo.len() > self.undo_limit {
            self.undo.pop_front();
        }
        while self.redo.len() > self.undo_limit {
            self.redo.pop_front();
        }
    }

    /// 应用归一化后的选区；选区实际改变时递增选区版本并断开连续键入合并。
    fn apply_selection(&mut self, selection: Selection, tracker: &mut OutcomeTracker) {
        if self.selection != selection {
            self.selection = selection;
            self.selection_version += 1;
            tracker.selection_changed = true;
            if self.transaction.is_none() {
                self.last_edit = None;
            }
        }
    }

    /// 用 `inserted` 替换 `range`，把选区折叠到替换文本末尾，并处理历史、合并与重做清除。
    #[allow(clippy::too_many_lines)]
    fn replace_range(
        &mut self,
        range: Range<usize>,
        inserted: &str,
        kind: EditKind,
        now: Duration,
        tracker: &mut OutcomeTracker,
    ) {
        let before_selection = self.selection;
        let before_text = self.text.clone();
        let typing = matches!(kind, EditKind::TypingInsert)
            && !inserted.is_empty()
            && !inserted.contains('\n');
        let insertion_at_caret = before_selection.is_collapsed()
            && range.start == before_selection.focus()
            && range.end == range.start;
        let merge_typing = typing
            && self.transaction.is_none()
            && self.undo_limit > 0
            && !self.undo.is_empty()
            && insertion_at_caret
            && self.last_edit.as_ref().is_some_and(|last| {
                last.caret == range.start
                    && now
                        .checked_sub(last.at)
                        .is_some_and(|elapsed| elapsed < UNDO_MERGE_INTERVAL)
            });
        if self.text.get(range.clone()) == Some(inserted) {
            let caret = normalize_offset_in(&self.text, range.start + inserted.len());
            self.apply_selection(Selection::new(caret, caret), tracker);
            return;
        }
        self.text.replace_range(range.clone(), inserted);
        self.version += 1;
        tracker.text_changed = true;
        let caret = normalize_offset_in(&self.text, range.start + inserted.len());
        self.apply_selection(Selection::new(caret, caret), tracker);
        if self.transaction.is_some() {
            return;
        }
        self.redo.clear();
        if self.undo_limit == 0 {
            self.last_edit = None;
            return;
        }
        let after = TextSnapshot {
            text: self.text.clone(),
            selection: self.selection,
        };
        if merge_typing && let Some(group) = self.undo.back_mut() {
            group.after = after;
            self.last_edit = Some(LastTypingEdit { at: now, caret });
            return;
        }
        let before = TextSnapshot {
            text: before_text,
            selection: before_selection,
        };
        self.undo.push_back(UndoGroup { before, after });
        while self.undo.len() > self.undo_limit {
            self.undo.pop_front();
        }
        self.last_edit = if typing {
            Some(LastTypingEdit { at: now, caret })
        } else {
            None
        };
    }

    /// 在替换选区之前把文本规范化并插入。
    fn insert_text(&mut self, text: &str, now: Duration, tracker: &mut OutcomeTracker) {
        let text = prepare_input(text, self.multiline);
        if text.is_empty() {
            return;
        }
        let range = self.selection.range();
        let kind = if self.selection.is_collapsed() && !text.contains('\n') {
            EditKind::TypingInsert
        } else {
            EditKind::Other
        };
        self.replace_range(range, &text, kind, now, tracker);
    }

    /// 向后删除：有选区删选区，否则删前一个 grapheme 或词边界区间；`by_word` 选择后者。
    fn delete_backward(&mut self, by_word: bool, now: Duration, tracker: &mut OutcomeTracker) {
        if !self.selection.is_collapsed() {
            let range = self.selection.range();
            self.replace_range(range, "", EditKind::Other, now, tracker);
            return;
        }
        let caret = self.selection.focus();
        let previous = if by_word {
            word_boundaries(&self.text)
                .into_iter()
                .filter(|boundary| *boundary < caret)
                .max()
        } else {
            previous_grapheme_boundary(&self.text, caret)
        };
        if let Some(previous) = previous {
            self.replace_range(previous..caret, "", EditKind::Other, now, tracker);
        }
    }

    /// 向前删除：有选区删选区，否则删后一个 grapheme 或词边界区间；`by_word` 选择后者。
    fn delete_forward(&mut self, by_word: bool, now: Duration, tracker: &mut OutcomeTracker) {
        if !self.selection.is_collapsed() {
            let range = self.selection.range();
            self.replace_range(range, "", EditKind::Other, now, tracker);
            return;
        }
        let caret = self.selection.focus();
        let next = if by_word {
            word_boundaries(&self.text)
                .into_iter()
                .find(|boundary| *boundary > caret)
        } else {
            next_grapheme_boundary(&self.text, caret)
        };
        if let Some(next) = next {
            self.replace_range(caret..next, "", EditKind::Other, now, tracker);
        }
    }

    /// 提交活动组字（如有），供选区/光标动作之前调用。
    fn commit_composition_before_selection(&mut self, tracker: &mut OutcomeTracker) {
        if self.composition.is_some() {
            self.commit_composition_with(tracker);
        }
    }

    /// 提交活动组字的实现；没有活动会话时不做任何事。
    fn commit_composition_with(&mut self, tracker: &mut OutcomeTracker) {
        let Some(session) = self.composition.take() else {
            return;
        };
        tracker.composition_changed = true;
        let text = prepare_input(&session.preedit, self.multiline);
        if text.is_empty() {
            return;
        }
        self.replace_range(
            session.range,
            &text,
            EditKind::Other,
            Duration::ZERO,
            tracker,
        );
        self.last_edit = None;
    }

    /// 取消活动组字的实现；丢弃 preedit 并断开合并。
    fn cancel_composition_with(&mut self, tracker: &mut OutcomeTracker) {
        if self.composition.take().is_some() {
            tracker.composition_changed = true;
            self.last_edit = None;
        }
    }

    /// 按目标移动光标或扩展选区；非扩展且已有选区时折叠到选区对应一端。
    fn move_caret(&mut self, motion: Motion, extend: bool, tracker: &mut OutcomeTracker) {
        let selection = self.selection;
        let target = if extend {
            motion_target(&self.text, motion, selection.focus())
        } else if !selection.is_collapsed() {
            let range = selection.range();
            match motion {
                Motion::PrevGrapheme
                | Motion::PrevWord
                | Motion::LineStart
                | Motion::DocumentStart => range.start,
                Motion::NextGrapheme | Motion::NextWord | Motion::LineEnd | Motion::DocumentEnd => {
                    range.end
                }
            }
        } else {
            motion_target(&self.text, motion, selection.focus())
        };
        let next = if extend {
            Selection::new(selection.anchor(), target)
        } else {
            Selection::new(target, target)
        };
        self.apply_selection(next, tracker);
    }

    /// 撤销一步：弹出最近组、压入重做栈并恢复该组的 before 文本与选区。
    fn undo_step(&mut self, tracker: &mut OutcomeTracker) {
        let Some(group) = self.undo.pop_back() else {
            return;
        };
        let snapshot = group.before.clone();
        self.redo.push_back(group);
        while self.redo.len() > self.undo_limit {
            self.redo.pop_front();
        }
        self.restore_snapshot(snapshot, tracker);
        self.last_edit = None;
    }

    /// 重做一步：弹出重做栈最近组、压回撤销栈并恢复该组的 after 文本与选区。
    fn redo_step(&mut self, tracker: &mut OutcomeTracker) {
        let Some(group) = self.redo.pop_back() else {
            return;
        };
        let snapshot = group.after.clone();
        self.undo.push_back(group);
        while self.undo.len() > self.undo_limit {
            self.undo.pop_front();
        }
        self.restore_snapshot(snapshot, tracker);
        self.last_edit = None;
    }

    /// 把文本与选区恢复成历史快照；文本或选区改变时递增相应版本并记录结果标志。
    fn restore_snapshot(&mut self, snapshot: TextSnapshot, tracker: &mut OutcomeTracker) {
        if self.text != snapshot.text {
            self.text = snapshot.text;
            self.version += 1;
            tracker.text_changed = true;
        }
        self.apply_selection(snapshot.selection, tracker);
    }
}

/// 一次编辑的文本与选区快照，撤销组记录 before/after 两份。
#[derive(Clone, Debug)]
struct TextSnapshot {
    text: String,
    selection: Selection,
}

/// 一个撤销/重做组：从 before 到 after 的一次可逆文本变化。
#[derive(Clone, Debug)]
struct UndoGroup {
    before: TextSnapshot,
    after: TextSnapshot,
}

/// 最近一次可合并连续键入的终点与时间。
#[derive(Clone, Debug)]
struct LastTypingEdit {
    at: Duration,
    caret: usize,
}

/// 显式事务开始前的状态快照；放弃时整体恢复。
#[derive(Clone, Debug)]
struct TransactionSnapshot {
    text: String,
    selection: Selection,
    undo: VecDeque<UndoGroup>,
    redo: VecDeque<UndoGroup>,
    composition: Option<Composition>,
    last_edit: Option<LastTypingEdit>,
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
    text_changed: bool,
    selection_changed: bool,
    composition_changed: bool,
    clipboard: Option<String>,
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

// ===== 接线层：父层共享句柄、TextInput 原语与元素节点 =====

/// 父层或组件持有的文本输入共享句柄：克隆共享同一缓冲区，`&self` 内部可变，包装内核 [`TextInputModel`]。
///
/// 每个输入控件显式持有/绑定一个句柄，没有全局「当前输入框」；一个缓冲区同一时间只允许一个可编辑控件绑定
/// （运行时用 [`TextInputState::bind_owner`] 检查，冲突时按 `component-api` 契约报告可读的挂载诊断）。
/// 克隆句柄跨重建保留同一缓冲区与内核状态（选区、撤销历史、组字会话）；互斥锁中毒按恢复处理（继续使用
/// 内部数据，不会因一次 panic 永久失效）；锁只包住一次内核调用、不跨回调持有（不会与回调里的再次访问死锁）。
///
/// - [`single_line`](Self::single_line)：TextField 用；换行/制表符归一化为空格；Enter 提交（不插入换行）；
/// - [`multiline`](Self::multiline)：TextArea 用；保留换行（CRLF/CR 归一化为 LF）；Enter 插入换行；
/// - [`text`](Self::text) 是已提交文本快照（不含 preedit）；[`set_text`](Self::set_text) 清空撤销/重做历史；
///   [`replace_text_with_history`](Self::replace_text_with_history) 把程序替换记为单个可撤销事务。
///
/// 键/IME/指针/几何/语义的纯接线在 crate 私有模块 `text_input_wiring`；运行时通过 [`TextInput`] 节点读取
/// 句柄与属性并驱动它。`TextInputState` 是 `Send + Sync`（`Arc<Mutex<..>>`），可跨线程持有；所有方法只做
/// 内存操作，不读主题/文件/时间/剪贴板。
#[derive(Clone)]
pub struct TextInputState {
    multiline: bool,
    inner: Arc<Mutex<TextInputStateInner>>,
}

/// 句柄内部的共享状态：编辑内核与当前绑定者（缓冲区身份/绑定诊断）。
#[allow(dead_code)] // binding 由 crate 内绑定检查读写，运行时接线（m4-text-wiring）接入前暂无生产调用点。
struct TextInputStateInner {
    model: TextInputModel,
    // 当前绑定的输入控件标识（运行时分配的稳定标识）；None 表示未绑定。
    binding: Option<u64>,
}

// crate 内身份/绑定/显示快照等方法由运行时与接线层调用；运行时接入前放行 dead_code（公共句柄方法照常使用）。
#[allow(dead_code)]
impl TextInputState {
    /// 创建一个空的单行输入句柄（TextField 用；单行归一化与 Enter 提交规则由接线层执行）。
    #[must_use]
    pub fn single_line() -> Self {
        Self::wrapping(TextInputModel::single_line())
    }

    /// 创建一个空的多行输入句柄（TextArea 用；保留换行，CRLF/CR 归一化为 LF）。
    #[must_use]
    pub fn multiline() -> Self {
        Self::wrapping(TextInputModel::new())
    }

    /// 用内核构造共享句柄。
    fn wrapping(model: TextInputModel) -> Self {
        Self {
            multiline: model.is_multiline(),
            inner: Arc::new(Mutex::new(TextInputStateInner {
                model,
                binding: None,
            })),
        }
    }

    /// 锁住内部状态；互斥锁中毒时取回内部值（临界区只有一次内核调用，不留下半改状态）。
    fn lock(&self) -> MutexGuard<'_, TextInputStateInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 是否多行句柄（决定 Enter 行为与粘贴归一化）。
    #[must_use]
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// 已提交文本的快照（LF 规范化；不含 preedit）。`on_change` 无载荷，应用在读消息时用它取值。
    #[must_use]
    pub fn text(&self) -> String {
        self.lock().model.text().to_owned()
    }

    /// 程序设置初始文本：规范化（单行换行/制表符转空格；多行 CRLF/CR 归一化为 LF）、取消活动组字、
    /// 清空撤销/重做历史、把光标放到文本末尾。不进入用户历史；不触发 on_change（需要通知时由调用方发消息）。
    /// 事务进行中时内核忽略该调用。
    pub fn set_text(&self, text: impl AsRef<str>) {
        let mut inner = self.lock();
        let _ = inner.model.set_text(text);
    }

    /// 面向用户的程序替换（例如清除按钮）：把文本替换记为**单个可撤销事务**并进入历史，光标放到末尾，
    /// 取消活动组字；文本改变时是 on_change 的来源（运行时按 `text_changed` 规则发一次）。
    pub fn replace_text_with_history(&self, text: impl AsRef<str>) {
        let mut inner = self.lock();
        let _ = inner.model.replace_text_with_history(text);
    }

    // ---- crate 内：运行时/适配层/接线层需要的接口 ----

    /// 缓冲区身份（`Arc` 指针）：同一句柄的克隆得到相同值；用于重建对齐与诊断。
    #[must_use]
    pub(crate) fn buffer_identity(&self) -> usize {
        Arc::as_ptr(&self.inner) as usize
    }

    /// 两个句柄是否指向同一缓冲区（同一 `TextInputState` 的克隆）。
    #[must_use]
    pub(crate) fn same_buffer(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// 尝试把缓冲区绑定到一个已挂载输入控件（`owner` 是运行时分配的稳定控件标识）。
    ///
    /// 已有其它控件绑定时返回 `Err(existing_owner)`：运行时据此报「一个缓冲区只能有一个可编辑控件」的
    /// 挂载诊断（不静默共享）。同一控件重复绑定（重建）幂等成功；绑定不改变内核状态。
    ///
    /// # Errors
    ///
    /// 返回当前占用该缓冲区的另一个控件标识。
    pub(crate) fn bind_owner(&self, owner: u64) -> Result<(), u64> {
        let mut inner = self.lock();
        match inner.binding {
            Some(existing) if existing != owner => Err(existing),
            _ => {
                inner.binding = Some(owner);
                Ok(())
            }
        }
    }

    /// 解除绑定（控件卸载/消失时调用）；只有当前绑定者能解除，解除后可重新绑定到别的控件。
    pub(crate) fn unbind_owner(&self, owner: u64) {
        let mut inner = self.lock();
        if inner.binding == Some(owner) {
            inner.binding = None;
        }
    }

    /// 当前绑定的控件标识；未绑定时为 `None`。
    #[must_use]
    pub(crate) fn bound_owner(&self) -> Option<u64> {
        self.lock().binding
    }

    /// 在锁内访问内核模型并返回闭包结果（一次调用持锁，不跨回调、不嵌套加锁）。
    pub(crate) fn with_model<R>(&self, run: impl FnOnce(&mut TextInputModel) -> R) -> R {
        let mut inner = self.lock();
        run(&mut inner.model)
    }

    /// 当前显示快照：未组字时等于已提交文本 + 模型选区/光标；组字时组合区间被 preedit 替换、
    /// 选区为 `None`、光标为 preedit 内光标（显示文本偏移），供排版、绘制、指针映射与 IME 候选锚定。
    #[must_use]
    pub(crate) fn display(&self) -> TextInputDisplay {
        let inner = self.lock();
        let model = &inner.model;
        match model.composition() {
            None => TextInputDisplay {
                text: model.text().to_owned(),
                caret: model.caret(),
                selection: Some(model.selection()),
                composition: None,
            },
            Some(composition) => {
                let range = composition.range();
                let preedit = composition.preedit();
                let text = model.text();
                let mut display =
                    String::with_capacity(text.len() - (range.end - range.start) + preedit.len());
                display.push_str(&text[..range.start]);
                display.push_str(preedit);
                display.push_str(&text[range.end..]);
                let start = range.start;
                let end = start + preedit.len();
                let caret = start + composition.caret();
                TextInputDisplay {
                    text: display,
                    caret,
                    selection: None,
                    composition: Some(DisplayComposition { start, end, caret }),
                }
            }
        }
    }
}

/// 文本输入原语 `TextInput<M>`：共享句柄 + 文本排版角色/tone + 占位/只读/禁用/无效属性 + 无载荷消息回调。
///
/// 由 `TextInput` 原语加字段框架组合成 `TextField`/`TextArea`（M5 组件）；单行/多行由绑定句柄决定，
/// 行数与可见行数由 `TextArea` 的布局约束给出。原语负责接线（焦点与键盘/IME/指针选区、编辑命令与事务、
/// 光标/选区/preedit 绘制与滚入、只读/禁用行为、textbox 语义与 SetValue）；不负责字段标签/说明/错误布局、
/// 清除按钮（组件用 `Pressable` + `on_press_with` 写回 `set_text("")` 并发 `on_change`）、提交按钮与业务校验。
///
/// 回调是**无载荷消息值**：`on_change` 只在已提交文本改变时发一次（应用读 `state.text()`；preedit 更新、
/// 仅移动光标不发）；`on_submit` 只在单行 Enter（非组字）时发一次（多行 Enter 只插入换行；多行是否用
/// 主修饰键+Enter 提交由 `TextArea` 组件决定，本原语不映射主修饰键+Enter）；`on_focus`/`on_blur` 由运行时在
/// 焦点变化时各发一次。回调返回 `M` 入队的语义由运行时负责。
///
/// 属性：`disabled` 不接收焦点/指针/编辑；`read_only` 可聚焦、可选择、可复制但不能修改文本与历史；
/// `invalid` 只影响语义与视觉，不改变文本也不拦截下一次输入（text-input.md §6）。文本用 `text_role`/`tone`
/// 选排版角色与语义颜色，不暴露字体、字号、字重或裸颜色。
///
/// 语义属性：`semantic_id`/`labelled_by`/`described_by`/`error_message(impl Into<SemanticId>)` 写入节点的
/// `SemanticAttrs`（与 `Pressable`/`FocusScope` 同一约定）；运行时用 `interaction::semantic_attrs_of` 从内到外
/// 合并读取（外层 `Element::semantic_id` 等附着可覆盖 id/labelled_by/error_message 并追加 described_by）。
/// `SemanticId` 是 `semantics` 的相对标识（非空、无 `/` 与空白）；名称/标签/说明/错误关系由字段组件通过
/// 语义属性建立，本原语不设置名称。
#[allow(clippy::struct_excessive_bools)] // disabled/read_only/invalid/required 是独立可同时成立的契约布尔属性。
pub struct TextInput<M: Clone + 'static> {
    state: TextInputState,
    text_role: TextRole,
    tone: TextTone,
    placeholder: Option<String>,
    disabled: bool,
    read_only: bool,
    invalid: bool,
    required: bool,
    min_rows: Option<u8>,
    max_rows: Option<u8>,
    on_change: Option<M>,
    on_submit: Option<M>,
    on_focus: Option<M>,
    on_blur: Option<M>,
    attrs: SemanticAttrs,
}

impl<M: Clone + 'static> TextInput<M> {
    /// 用父层共享句柄创建一个输入原语：默认 `TextRole::Body`、`TextTone::Primary`、可编辑、非只读、非无效、
    /// 无占位文字、无回调。
    #[must_use]
    pub fn new(state: TextInputState) -> Self {
        Self {
            state,
            text_role: TextRole::Body,
            tone: TextTone::Primary,
            placeholder: None,
            disabled: false,
            read_only: false,
            invalid: false,
            required: false,
            min_rows: None,
            max_rows: None,
            on_change: None,
            on_submit: None,
            on_focus: None,
            on_blur: None,
            attrs: SemanticAttrs::default(),
        }
    }

    /// 文本的排版角色（默认 `TextRole::Body`；决定字号/行高/字体栈 token，不接受裸字号或族名）。
    #[must_use]
    pub fn text_role(mut self, role: TextRole) -> Self {
        self.text_role = role;
        self
    }

    /// 文本的语义 tone（默认 `TextTone::Primary`；颜色经角色映射到 `color.text.*`）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 占位文字（文本为空时由绘制层显示；不进入值、不影响 on_change 与语义值）。
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// 禁用：不接收焦点、指针与编辑（运行时据此拒绝路由；语义 `states.disabled`）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 只读：可聚焦、可选择、可复制，不能修改文本与历史（语义 `states.read_only`；SetValue 被拒绝）。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// 校验失败：只影响语义/视觉（`states.invalid`），不改变文本也不拦截下一次输入。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 必填（语义 `states.required`；不改变编辑行为与文本）。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 显式可访问名称（覆盖按 `labelled_by` 标签文本派生的名称；字段组件把可见标签文本传进来，
    /// `show_label(false)` 隐藏可见标签时仍保留名称）。
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.attrs.name = Some(name.into());
        self
    }

    /// 最小可见行数（≥1；0 按 1）：多行输入至少按这么多行高布局（字段组件据 `TextAreaHeight` 设置）。
    /// 单行输入忽略；高度由运行时按真实主题的正文行高换算（组件层不读裸像素）。
    #[must_use]
    pub fn min_rows(mut self, rows: u8) -> Self {
        self.min_rows = Some(if rows == 0 { 1 } else { rows });
        self
    }

    /// 最大可见行数（≥1；0 按 1；小于最小行数时按最小行数）：超过后内容裁剪，由外层字段/内部滚动承载。
    /// 单行输入忽略；与 `min_rows` 一起表达 `TextAreaHeight` 的固定/自动增高高度范围。
    #[must_use]
    pub fn max_rows(mut self, rows: u8) -> Self {
        self.max_rows = Some(if rows == 0 { 1 } else { rows });
        self
    }

    /// 已提交文本改变时发出的无载荷消息（preedit 更新、仅移动光标不发；应用读 `state.text()`）。
    #[must_use]
    pub fn on_change(mut self, message: M) -> Self {
        self.on_change = Some(message);
        self
    }

    /// 单行 Enter 提交时发出的消息（多行 Enter 插入换行不触发；组字中 Enter 只确认组字，不提交）。
    #[must_use]
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// 获得焦点时发出的消息（由运行时在焦点变化时发一次）。
    #[must_use]
    pub fn on_focus(mut self, message: M) -> Self {
        self.on_focus = Some(message);
        self
    }

    /// 失去焦点时发出的消息（由运行时在焦点变化时发一次）。
    #[must_use]
    pub fn on_blur(mut self, message: M) -> Self {
        self.on_blur = Some(message);
        self
    }

    /// 相对语义 id（相对当前语义作用域，见组件契约 §6.6）；运行时按 `semantic_attrs_of` 合并读取。
    #[must_use]
    pub fn semantic_id(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.id = Some(id.into());
        self
    }

    /// 关联标签节点（相对当前语义作用域的 id；字段组件用它指向 label）。
    #[must_use]
    pub fn labelled_by(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.labelled_by = Some(id.into());
        self
    }

    /// 关联描述节点（相对当前语义作用域的 id）；按调用顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn described_by(mut self, id: impl Into<SemanticId>) -> Self {
        let id = id.into();
        if !self.attrs.described_by.contains(&id) {
            self.attrs.described_by.push(id);
        }
        self
    }

    /// 关联错误消息节点（相对当前语义作用域的 id；字段组件用它指向错误文案）。
    #[must_use]
    pub fn error_message(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.error_message = Some(id.into());
        self
    }
}

/// `TextInput` 的元素树节点（crate 内运行时用 `node.as_any().downcast_ref::<TextInputNode<M>>()` 读取）。
///
/// 子元素为空、静态校验没有诊断（单行/多行与 TextField/TextArea 的匹配由 M5 字段组件校验；同一句柄被两个
/// 已挂载控件绑定是运行时挂载诊断，用 `TextInputState::bind_owner` 检查）。节点不是 `Clone`：元素树重建时
/// 由视图函数重新构造，父层句柄（`TextInputState`）的克隆保持同一缓冲区。节点自身携带 `SemanticAttrs`
/// （`semantic_id`/`labelled_by`/`described_by`/`error_message`），运行时用 `interaction::semantic_attrs_of`
/// 与外层语义附着合并读取（合并链的底层）。
#[allow(dead_code)]
// 运行时通过 downcast 读取句柄/属性/回调；运行时接线接入前暂无生产读取方。
#[allow(clippy::struct_excessive_bools)] // 与 TextInput 同：disabled/read_only/invalid/required 独立成立。
pub(crate) struct TextInputNode<M: Clone + 'static> {
    state: TextInputState,
    text_role: TextRole,
    tone: TextTone,
    placeholder: Option<String>,
    disabled: bool,
    read_only: bool,
    invalid: bool,
    required: bool,
    min_rows: Option<u8>,
    max_rows: Option<u8>,
    on_change: Option<M>,
    on_submit: Option<M>,
    on_focus: Option<M>,
    on_blur: Option<M>,
    attrs: SemanticAttrs,
}

#[allow(dead_code)]
impl<M: Clone + 'static> TextInputNode<M> {
    /// 绑定的共享句柄。
    #[must_use]
    pub(crate) fn state(&self) -> &TextInputState {
        &self.state
    }

    /// 文本排版角色。
    #[must_use]
    pub(crate) fn text_role(&self) -> TextRole {
        self.text_role
    }

    /// 文本语义 tone。
    #[must_use]
    pub(crate) fn tone(&self) -> TextTone {
        self.tone
    }

    /// 占位文字；未设置时为 `None`。
    #[must_use]
    pub(crate) fn placeholder(&self) -> Option<&str> {
        self.placeholder.as_deref()
    }

    /// 是否禁用。
    #[must_use]
    pub(crate) fn disabled(&self) -> bool {
        self.disabled
    }

    /// 是否只读。
    #[must_use]
    pub(crate) fn read_only(&self) -> bool {
        self.read_only
    }

    /// 是否校验失败。
    #[must_use]
    pub(crate) fn invalid(&self) -> bool {
        self.invalid
    }

    /// 是否必填（语义 `states.required`）。
    #[must_use]
    pub(crate) fn required(&self) -> bool {
        self.required
    }

    /// 最小可见行数（规范化后；未设置时为 `None`）。
    #[must_use]
    pub(crate) fn min_rows(&self) -> Option<u8> {
        self.min_rows
    }

    /// 最大可见行数（规范化后；未设置时为 `None`）。
    #[must_use]
    pub(crate) fn max_rows(&self) -> Option<u8> {
        self.max_rows
    }

    /// `on_change` 的无载荷消息（已提交文本改变时发一次）。
    #[must_use]
    pub(crate) fn on_change_message(&self) -> Option<&M> {
        self.on_change.as_ref()
    }

    /// `on_submit` 的无载荷消息（单行 Enter 提交时发一次）。
    #[must_use]
    pub(crate) fn on_submit_message(&self) -> Option<&M> {
        self.on_submit.as_ref()
    }

    /// `on_focus` 的无载荷消息。
    #[must_use]
    pub(crate) fn on_focus_message(&self) -> Option<&M> {
        self.on_focus.as_ref()
    }

    /// `on_blur` 的无载荷消息。
    #[must_use]
    pub(crate) fn on_blur_message(&self) -> Option<&M> {
        self.on_blur.as_ref()
    }

    /// 语义附着属性（相对 id、标签/描述/错误关系；由 `interaction::semantic_attrs_of` 从内到外合并读取）。
    #[must_use]
    pub(crate) fn semantic_attrs(&self) -> &SemanticAttrs {
        &self.attrs
    }
}

impl<M: Clone + 'static> ElementNode<M> for TextInputNode<M> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "text-input"
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 多行输入只规范化换行；单行输入把换行与制表符转成空格。
    #[test]
    fn prepare_input_normalizes_newlines_and_single_line_whitespace() {
        assert_eq!(prepare_input("a\r\nb\rc\nd\te", true), "a\nb\nc\nd\te");
        assert_eq!(prepare_input("a\r\nb\rc\nd\te", false), "a b c d e");
        assert_eq!(prepare_input("a\r\n\r\nb", false), "a  b");
    }

    /// grapheme 边界覆盖组合音标、ZWJ 家庭序列与键帽序列，偏移是 UTF-8 字节。
    #[test]
    fn grapheme_boundaries_cover_combining_zwj_and_keycap_clusters() {
        let text = "a\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}";
        assert_eq!(grapheme_boundaries(text), vec![0, 3, 28, 35]);
        assert_eq!(text.len(), 35);
        assert_eq!(grapheme_boundaries(""), vec![0]);
    }

    /// 任意字节偏移夹到文本范围并吸附到最近 grapheme 边界；等距时取较早边界。
    #[test]
    fn normalize_offset_snaps_to_nearest_boundary_and_clamps() {
        let combining = "a\u{0301}b";
        assert_eq!(normalize_offset_in(combining, 0), 0);
        assert_eq!(normalize_offset_in(combining, 1), 0);
        assert_eq!(normalize_offset_in(combining, 2), 3);
        assert_eq!(normalize_offset_in(combining, 3), 3);
        assert_eq!(normalize_offset_in(combining, 99), combining.len());
        let cjk = "中文";
        assert_eq!(normalize_offset_in(cjk, 2), 3);
        assert_eq!(normalize_offset_in(cjk, 4), 3);
        assert_eq!(normalize_offset_in(cjk, 5), 6);
        // 4 字节 emoji 的中点与两侧等距，取较早边界 0。
        assert_eq!(normalize_offset_in("😀", 2), 0);
        assert_eq!(normalize_offset_in("😀", 3), 4);
        assert_eq!(normalize_offset_in("", 4), 0);
    }

    /// 词边界按 UAX #29 的 split_word_bounds 生成，至少包含起点与终点且单调去重。
    #[test]
    fn word_boundaries_cover_words_and_whitespace() {
        let boundaries = word_boundaries("hello world");
        assert_eq!(boundaries, vec![0, 5, 6, 11]);
        let boundaries = word_boundaries("中文");
        assert_eq!(boundaries.first(), Some(&0));
        assert_eq!(boundaries.last(), Some(&6));
        assert!(boundaries.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(word_boundaries(""), vec![0]);
    }

    /// 行首/行尾按 LF 分隔的逻辑行计算。
    #[test]
    fn line_start_and_end_use_lf_separated_lines() {
        let text = "ab\ncd\nef";
        assert_eq!(line_start(text, 0), 0);
        assert_eq!(line_end(text, 0), 2);
        assert_eq!(line_start(text, 2), 0);
        assert_eq!(line_end(text, 2), 2);
        assert_eq!(line_start(text, 3), 3);
        assert_eq!(line_end(text, 4), 5);
        assert_eq!(line_start(text, 6), 6);
        assert_eq!(line_end(text, 8), 8);
    }

    /// 选区的 range 与方向无关，折叠选区范围为空。
    #[test]
    fn selection_range_orders_anchor_and_focus() {
        let forward = Selection::new(2, 7);
        assert_eq!(forward.range(), 2..7);
        let backward = Selection::new(7, 2);
        assert_eq!(backward.range(), 2..7);
        assert_eq!(Selection::new(4, 4).range(), 4..4);
        assert!(Selection::new(4, 4).is_collapsed());
        assert!(!backward.is_collapsed());
    }

    /// TextInput 的语义属性写入节点 `SemanticAttrs`；外层 `Element::semantic_id` 等附着按 interaction 的
    /// 合并约定覆盖/追加；`semantic_attrs_of` 直接读取 TextInputNode 自身属性。
    #[test]
    fn semantic_attributes_of_text_input_merge_with_element_attachments() {
        use crate::interaction::{SemanticAttrs, semantic_attrs_of};

        let state = TextInputState::single_line();
        // 未设置语义属性时是默认值。
        let plain: Element<()> = TextInput::<()>::new(state.clone()).into();
        assert_eq!(semantic_attrs_of(&plain), SemanticAttrs::default());
        // 四个 builder 写入节点自身属性；described_by 按顺序累积并去重。
        let node_element: Element<()> = TextInput::<()>::new(state.clone())
            .semantic_id("recipient")
            .labelled_by("label")
            .described_by("hint")
            .described_by("hint")
            .described_by("extra")
            .error_message("error")
            .into();
        assert!(node_element.validate().is_ok());
        let node = node_element
            .node()
            .as_any()
            .downcast_ref::<TextInputNode<()>>()
            .expect("TextInput 元素节点应为 TextInputNode");
        let attrs = node.semantic_attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("recipient"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("label")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["hint", "extra"],
            "described_by 按顺序累积并去重"
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("error")
        );
        let direct = semantic_attrs_of(&node_element);
        assert_eq!(
            direct.id.as_ref().map(SemanticId::as_str),
            Some("recipient")
        );
        assert_eq!(direct.described_by.len(), 2);
        assert!(!direct.scope);
        // 外层 Element 语义附着（同一约定）：id/labelled_by/error_message 后者覆盖，described_by 追加去重，
        // semantic_scope 取或；内层 TextInput 节点属性是合并链的底层。
        let wrapped = node_element
            .described_by("hint")
            .described_by("outer-hint")
            .semantic_id("outer")
            .labelled_by("outer-label")
            .error_message("outer-error")
            .semantic_scope();
        let merged = semantic_attrs_of(&wrapped);
        assert_eq!(merged.id.as_ref().map(SemanticId::as_str), Some("outer"));
        assert_eq!(
            merged.labelled_by.as_ref().map(SemanticId::as_str),
            Some("outer-label")
        );
        assert_eq!(
            merged.error_message.as_ref().map(SemanticId::as_str),
            Some("outer-error")
        );
        assert_eq!(
            merged
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["hint", "extra", "outer-hint"]
        );
        assert!(merged.scope);
        // 只读/禁用等属性不影响语义附着；语义描述仍给出相同的角色/值/状态（§semantics 的接线在 text_input_wiring）。
        let disabled: Element<()> = TextInput::new(state)
            .disabled(true)
            .semantic_id("off")
            .into();
        let disabled_attrs = semantic_attrs_of(&disabled);
        assert_eq!(
            disabled_attrs.id.as_ref().map(SemanticId::as_str),
            Some("off")
        );
    }
}
