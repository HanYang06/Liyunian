//! 固定种子的随机编辑序列不变量测试与单步撤销/重做可逆性测试。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::doc_markdown,
    clippy::too_many_lines
)]

use std::time::Duration;

use gelv_ui::text_input::{EditCommand, Motion, Selection, TextInputModel};
use unicode_segmentation::UnicodeSegmentation;

/// 固定种子的 xorshift64* 伪随机数发生器；不依赖外部随机源。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next() % upper as u64) as usize
        }
    }
}

/// 参与随机文本的典型片段：拉丁、CJK、组合音标、ZWJ 家庭、键帽、空白、换行与控制符。
const TOKENS: &[&str] = &[
    "a",
    "B",
    "中",
    "e\u{0301}",
    "👨\u{200d}👩\u{200d}👧\u{200d}👦",
    "1\u{fe0f}\u{20e3}",
    " ",
    "\n",
    "hello",
    "world",
    "\r\n",
    "\t",
    "！",
];

/// 用随机 token 拼出一段文本；可能为空。
fn random_text(rng: &mut Rng, max_tokens: usize) -> String {
    let count = rng.below(max_tokens + 1);
    let mut text = String::new();
    for _ in 0..count {
        text.push_str(TOKENS[rng.below(TOKENS.len())]);
    }
    text
}

/// 文本的全部 extended grapheme cluster 边界，含 0 与结尾。
fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut boundaries = vec![0usize];
    for (index, grapheme) in text.grapheme_indices(true) {
        boundaries.push(index + grapheme.len());
    }
    boundaries
}

/// 每次操作后都必须成立的结构性不变量。
fn assert_invariants(state: &TextInputModel, context: &str) {
    let text = state.text();
    assert!(!text.contains('\r'), "{context}: CR 未规范化: {text:?}");
    if !state.is_multiline() {
        assert!(!text.contains('\n'), "{context}: 单行文本含 LF: {text:?}");
        assert!(!text.contains('\t'), "{context}: 单行文本含 TAB: {text:?}");
    }
    let boundaries = grapheme_boundaries(text);
    let selection = state.selection();
    assert!(
        selection.anchor() <= text.len() && selection.focus() <= text.len(),
        "{context}: 选区越界 {selection:?} / {}",
        text.len()
    );
    assert!(
        boundaries.contains(&selection.anchor()),
        "{context}: anchor {} 不在 grapheme 边界 {boundaries:?} of {text:?}",
        selection.anchor()
    );
    assert!(
        boundaries.contains(&selection.focus()),
        "{context}: focus {} 不在 grapheme 边界 {boundaries:?} of {text:?}",
        selection.focus()
    );
    assert_eq!(state.caret(), selection.focus());
    if selection.is_collapsed() {
        assert_eq!(state.selected_text(), "");
    } else {
        assert_eq!(state.selected_text(), &text[selection.range()]);
    }
    if let Some(composition) = state.composition() {
        let range = composition.range();
        assert!(
            range.start <= range.end && range.end <= text.len(),
            "{context}: 组合区间越界 {range:?} / {}",
            text.len()
        );
        assert!(
            boundaries.contains(&range.start) && boundaries.contains(&range.end),
            "{context}: 组合区间端点不在 grapheme 边界 {range:?} / {boundaries:?}"
        );
        let preedit_boundaries = grapheme_boundaries(composition.preedit());
        assert!(
            preedit_boundaries.contains(&composition.caret()),
            "{context}: preedit 光标 {} 不在 grapheme 边界 {preedit_boundaries:?} of {:?}",
            composition.caret(),
            composition.preedit()
        );
    }
    // 撤销/重做深度不超过上限，且组合区间只在文本内。
    assert!(state.undo_depth() <= state.undo_limit());
    assert!(state.redo_depth() <= state.undo_limit());
}

/// 随机生成一条移动命令的 motion 部分。
fn random_motion(rng: &mut Rng) -> Motion {
    match rng.below(8) {
        0 => Motion::PrevGrapheme,
        1 => Motion::NextGrapheme,
        2 => Motion::PrevWord,
        3 => Motion::NextWord,
        4 => Motion::LineStart,
        5 => Motion::LineEnd,
        6 => Motion::DocumentStart,
        _ => Motion::DocumentEnd,
    }
}

/// 随机生成一条编辑命令。
fn random_command(rng: &mut Rng) -> EditCommand {
    match rng.below(17) {
        0..=3 => EditCommand::InsertText(random_text(rng, 3)),
        4 => EditCommand::InsertNewline,
        5 => EditCommand::Backspace,
        6 => EditCommand::Delete,
        7 => EditCommand::BackspaceWord,
        8 => EditCommand::DeleteWord,
        9 => EditCommand::Move {
            motion: random_motion(rng),
            extend: rng.next() % 2 == 0,
        },
        10 => EditCommand::SelectAll,
        11 => EditCommand::Copy,
        12 => EditCommand::Cut,
        13 => EditCommand::Paste(random_text(rng, 3)),
        14 => EditCommand::Undo,
        15 => EditCommand::Redo,
        _ => EditCommand::Move {
            motion: Motion::NextWord,
            extend: false,
        },
    }
}

#[test]
fn random_edit_sequences_keep_text_selection_and_composition_valid() {
    let mut rng = Rng(0x5eed_1234_9e37_79b9);
    for trial in 0..24u64 {
        let multiline = trial % 2 == 0;
        let mut state = if multiline {
            TextInputModel::new().with_undo_limit(6)
        } else {
            TextInputModel::single_line().with_undo_limit(6)
        };
        let mut time_ms = 0u64;
        let mut last_version = state.version();
        let mut last_selection_version = state.selection_version();
        for step in 0..160 {
            time_ms += rng.next() % 900;
            let now = Duration::from_millis(time_ms);
            let op = rng.below(28);
            match op {
                0..=17 => {
                    let command = random_command(&mut rng);
                    state.apply(command, now);
                }
                18 => {
                    let anchor = rng.below(state.len() + 3);
                    let focus = rng.below(state.len() + 3);
                    state.set_selection(anchor, focus);
                }
                19 => {
                    state.set_caret(rng.below(state.len() + 3));
                }
                20 => {
                    let preedit = random_text(&mut rng, 2);
                    let caret = rng.below(preedit.len() + 2);
                    state.update_preedit(preedit, Some(caret));
                }
                21 => {
                    state.commit_composition();
                }
                22 => {
                    state.cancel_composition();
                }
                23 => {
                    state.begin_composition();
                }
                24 => {
                    state.blur(rng.next() % 2 == 0);
                }
                25 => {
                    state.begin_transaction();
                }
                26 => {
                    if rng.next() % 2 == 0 {
                        state.commit_transaction();
                    } else {
                        state.abort_transaction();
                    }
                }
                _ => {
                    if rng.next() % 6 == 0 {
                        let text = random_text(&mut rng, 4);
                        if rng.next() % 2 == 0 {
                            state.set_text(text);
                        } else {
                            state.replace_text_with_history(text);
                        }
                    } else {
                        state.apply(EditCommand::Copy, now);
                    }
                }
            }
            assert!(
                state.version() >= last_version,
                "trial {trial} step {step}: 文本版本号回退"
            );
            assert!(
                state.selection_version() >= last_selection_version,
                "trial {trial} step {step}: 选区版本号回退"
            );
            last_version = state.version();
            last_selection_version = state.selection_version();
            assert_invariants(&state, &format!("trial {trial} step {step} op {op}"));
        }
        // 收尾：结束悬挂的组字与事务后不变量仍成立。
        state.blur(true);
        state.commit_transaction();
        assert_invariants(&state, &format!("trial {trial} final"));
    }
}

#[test]
fn random_single_edits_are_reversible_by_undo_and_redo() {
    let mut rng = Rng(0x0bad_c0de_1234_5678);
    for _ in 0..400 {
        let mut state = TextInputModel::new().with_undo_limit(16);
        state.set_text(random_text(&mut rng, 6));
        let length = state.len();
        state.set_selection(rng.below(length + 1), rng.below(length + 1));
        let before_text = state.text().to_owned();
        let before_selection = state.selection();

        let command = match rng.below(8) {
            0 => EditCommand::Backspace,
            1 => EditCommand::Delete,
            2 => EditCommand::BackspaceWord,
            3 => EditCommand::DeleteWord,
            4 => {
                let mut text = random_text(&mut rng, 2);
                if text.is_empty() {
                    text.push('x');
                }
                EditCommand::Paste(text)
            }
            5 => EditCommand::InsertNewline,
            6 => {
                let mut text = random_text(&mut rng, 2);
                if text.is_empty() {
                    text.push('y');
                }
                EditCommand::InsertText(text)
            }
            _ => EditCommand::Cut,
        };
        let now = Duration::from_millis(rng.below(1000) as u64);
        let outcome = state.apply(command, now);
        if !outcome.text_changed() {
            continue;
        }
        assert_eq!(state.undo_depth(), 1);
        let after_text = state.text().to_owned();
        let after_selection = state.selection();

        let undo = state.apply(EditCommand::Undo, Duration::ZERO);
        assert!(undo.text_changed());
        assert_eq!(state.text(), before_text);
        assert_eq!(state.selection(), before_selection);
        let redo = state.apply(EditCommand::Redo, Duration::ZERO);
        assert!(redo.text_changed());
        assert_eq!(state.text(), after_text);
        assert_eq!(state.selection(), after_selection);
    }
}

#[test]
fn random_multi_step_histories_undo_and_redo_all_the_way_back_and_forth() {
    let mut rng = Rng(0x1234_5678_9abc_def0);
    for _ in 0..80 {
        let mut state = TextInputModel::new().with_undo_limit(32);
        let mut snapshots: Vec<(String, Selection)> = Vec::new();
        snapshots.push((state.text().to_owned(), state.selection()));
        for _ in 0..12 {
            // 非键入编辑，各自独立成组，便于逐组核对可逆性。
            let command = match rng.below(5) {
                0 => EditCommand::Backspace,
                1 => EditCommand::Delete,
                2 => {
                    let mut text = random_text(&mut rng, 2);
                    if text.is_empty() {
                        text.push('z');
                    }
                    EditCommand::Paste(text)
                }
                3 => EditCommand::InsertNewline,
                _ => EditCommand::Cut,
            };
            let outcome = state.apply(command, Duration::from_millis(rng.below(100) as u64));
            if outcome.text_changed() {
                snapshots.push((state.text().to_owned(), state.selection()));
            }
        }
        // 逐步撤销，回到每个历史快照；再逐步重做。
        let last = snapshots.len() - 1;
        for (text, selection) in snapshots[..last].iter().rev() {
            assert!(
                state
                    .apply(EditCommand::Undo, Duration::ZERO)
                    .text_changed()
            );
            assert_eq!(state.text(), text.as_str());
            assert_eq!(state.selection(), *selection);
        }
        for (text, selection) in &snapshots[1..] {
            assert!(
                state
                    .apply(EditCommand::Redo, Duration::ZERO)
                    .text_changed()
            );
            assert_eq!(state.text(), text.as_str());
            assert_eq!(state.selection(), *selection);
        }
    }
}
