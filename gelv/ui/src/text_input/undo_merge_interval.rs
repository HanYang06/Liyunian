//! text_input 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 合并连续键入的默认时间间隔：停顿达到该间隔时断开撤销组。
pub const UNDO_MERGE_INTERVAL: Duration = Duration::from_millis(500);

/// 默认的撤销组上限。
pub const DEFAULT_UNDO_LIMIT: usize = 100;

/// 一次选区：`anchor` 是固定端，`focus` 是活动端；两者相等时是插入光标。
///
/// 值本身不校验边界；[`TextInputModel`] 在设置选区时把端点夹到文本范围并吸附到 grapheme 边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub(super) anchor: usize,
    pub(super) focus: usize,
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
    pub(super) text_changed: bool,
    pub(super) selection_changed: bool,
    pub(super) composition_changed: bool,
    pub(super) version: u64,
    pub(super) selection: Selection,
    pub(super) clipboard: Option<String>,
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
    pub(super) preedit: String,
    pub(super) caret: usize,
    pub(super) range: Range<usize>,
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
    pub(super) text: String,
    pub(super) selection: Selection,
    pub(super) version: u64,
    pub(super) selection_version: u64,
    pub(super) undo: VecDeque<UndoGroup>,
    pub(super) redo: VecDeque<UndoGroup>,
    pub(super) undo_limit: usize,
    pub(super) multiline: bool,
    pub(super) composition: Option<Composition>,
    pub(super) last_edit: Option<LastTypingEdit>,
    pub(super) transaction: Option<TransactionSnapshot>,
}

impl Default for TextInputModel {
    fn default() -> Self {
        Self::new()
    }
}
