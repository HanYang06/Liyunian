//! text_input 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
    pub(super) fn with_config(multiline: bool, undo_limit: usize) -> Self {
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
    pub(super) fn outcome(&self, tracker: OutcomeTracker) -> EditOutcome {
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
    pub(super) fn trim_history(&mut self) {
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
    pub(super) fn apply_selection(&mut self, selection: Selection, tracker: &mut OutcomeTracker) {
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
    pub(super) fn replace_range(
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
    pub(super) fn insert_text(&mut self, text: &str, now: Duration, tracker: &mut OutcomeTracker) {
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
    pub(super) fn delete_backward(
        &mut self,
        by_word: bool,
        now: Duration,
        tracker: &mut OutcomeTracker,
    ) {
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
    pub(super) fn delete_forward(
        &mut self,
        by_word: bool,
        now: Duration,
        tracker: &mut OutcomeTracker,
    ) {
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
    pub(super) fn commit_composition_before_selection(&mut self, tracker: &mut OutcomeTracker) {
        if self.composition.is_some() {
            self.commit_composition_with(tracker);
        }
    }

    /// 提交活动组字的实现；没有活动会话时不做任何事。
    pub(super) fn commit_composition_with(&mut self, tracker: &mut OutcomeTracker) {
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
    pub(super) fn cancel_composition_with(&mut self, tracker: &mut OutcomeTracker) {
        if self.composition.take().is_some() {
            tracker.composition_changed = true;
            self.last_edit = None;
        }
    }

    /// 按目标移动光标或扩展选区；非扩展且已有选区时折叠到选区对应一端。
    pub(super) fn move_caret(
        &mut self,
        motion: Motion,
        extend: bool,
        tracker: &mut OutcomeTracker,
    ) {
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
    pub(super) fn undo_step(&mut self, tracker: &mut OutcomeTracker) {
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
    pub(super) fn redo_step(&mut self, tracker: &mut OutcomeTracker) {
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
    pub(super) fn restore_snapshot(
        &mut self,
        snapshot: TextSnapshot,
        tracker: &mut OutcomeTracker,
    ) {
        if self.text != snapshot.text {
            self.text = snapshot.text;
            self.version += 1;
            tracker.text_changed = true;
        }
        self.apply_selection(snapshot.selection, tracker);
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
    pub(super) multiline: bool,
    pub(super) inner: Arc<Mutex<TextInputStateInner>>,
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
    pub(super) fn wrapping(model: TextInputModel) -> Self {
        Self {
            multiline: model.is_multiline(),
            inner: Arc::new(Mutex::new(TextInputStateInner {
                model,
                binding: None,
            })),
        }
    }

    /// 锁住内部状态；互斥锁中毒时取回内部值（临界区只有一次内核调用，不留下半改状态）。
    pub(super) fn lock(&self) -> MutexGuard<'_, TextInputStateInner> {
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
