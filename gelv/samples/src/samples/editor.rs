//! 大文本与中文编辑样例（`samples::editor`，engineering-foundation §4.5 第五个薄集成样例）。
//!
//! 场景：一篇长中文文稿的编辑器页（根 `ScrollArea` 纵向滚动）：
//! - `TextField` 标题（必填、placeholder、`on_change`）；
//! - `TextArea` 正文（必填、`TextAreaHeight::auto_grow(6, 14)`、多行/长中文、placeholder、`on_change` 与
//!   主修饰键+Enter 的 `on_submit`、错误校验 `error`/`body_error`）；
//! - 操作按钮（`Button::secondary/primary`）：载入长文、清空、提交；
//! - 字数/行数/修改次数/提交次数计数与 `semantic_live(Polite)` 状态文本；
//! - `TextArea` 只读预览（`read_only(true)`，可聚焦/选择/复制，不改文本、不发 `on_change`）；
//! - `TextArea` 禁用草稿（`disabled(true)` + 错误 + 说明：禁用时抑制错误、说明仍显示）。
//!
//! 文案全部为中文，含全角标点、换行与 emoji，用于验证长文本换行/测量/绘制与滚动。样例只组合
//! `gelv_components` / `gelv_ui` 的公开 API：不新增节点、不碰 GPUI 类型、不引入存储/网络/真实邮件协议。
//! 真实窗口行为（键入、选区、粘贴、Enter/主修饰键+Enter、IME `apply_ime` 提交路径、滚动与焦点滚入、
//! 只读/禁用、错误校验与 150% 缩放）见 `tests/editor.rs` 与 `tests/editor_zoom.rs`；真实微软拼音的
//! 组字/候选窗口/取消/失焦人工门禁仍未做（见 `gelv/ui/README` §17 与 `docs/notes/2026-12-27/2026-12-27-sample-editor.md`）。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Button, Element, HStack, ScrollArea, ScrollAxis, ScrollState, SizeRule, Text, TextArea,
    TextAreaHeight, TextField, TextInputState, TextTone, VStack, tokens,
};
use gelv_ui::MessageSender;
use gelv_ui::semantics::Live;

/// 初始标题（中文）。
pub const EDITOR_TITLE: &str = "秋日手记";
/// 正文长度上限（字符数；`char` 计数不是 UTF-16 码元）。
pub const MAX_EDITOR_CHARS: usize = 1200;
/// 初始正文：短篇中文（含全角标点、换行与 emoji），默认落在 `AutoGrow` 的最小 6 行内。
pub const EDITOR_INITIAL_TEXT: &str = "雨落在青石板上，檐下的风铃轻轻响着。\n我推开窗，看见远处的山被雾遮住了一半。\n“今天适合写信。”她说着，把一杯热茶放在桌角。 🍵\n窗外的灯一盏一盏亮起来，像有人在夜里仔细地数着什么。";
/// 长文正文：十余行中文，超过 `AutoGrow` 上限（14 行）从而验证输入高度夹取、内部滚动与外层滚动。
pub const EDITOR_LONG_TEXT: &str = "第一章 · 山城夜雨\n\n雨落在青石板上，檐下的风铃轻轻响着。我推开窗，看见远处的山被雾遮住了一半。\n“今天适合写信。”她说着，把一杯热茶放在桌角。\n窗外的灯一盏一盏亮起来，像有人在夜里仔细地数着什么。\n\n第二章 · 旧信\n\n抽屉里压着几封没有寄出的信。信纸已经泛黄，字迹却仍然清楚：“见字如面，别来无恙。”\n我读到一半，忽然想起那年冬天，车站的广播反复念着晚点的车次，而我们在雪里等了很久。\n\n第三章 · 天明\n\n天快亮的时候，雨终于停了。远处传来第一班车的引擎声，街角的面馆升起了白汽。\n我在信末添上一句：“等山茶开了，我就回来。”然后把信折好，放进外套的内袋里。\n\n（长文样例：用于验证多行中文换行、滚动容器滚入、AutoGrow 达到最大可见行数后的内容裁剪，以及只读预览同步。）";
/// 禁用草稿的初始内容。
pub const EDITOR_DISABLED_NOTE: &str =
    "禁用草稿：这里保留一段说明，禁用时不接受编辑、不产生事件、不显示错误。";
/// 底部备注（单行短文本）的初始内容；用于验证滚动区域底部的焦点滚入。
pub const EDITOR_NOTE_TEXT: &str = "校对：标点与分段检查";

/// 编辑器样例的父层状态：五个 `TextInputState` 句柄、一个 `ScrollState` 句柄与页面字段。
///
/// 句柄由页面持有并跨重建共享（缓冲区、撤销历史与滚动偏移随父层存活）；`body_error`/`edits`/`submitted`/
/// `status`/`log` 是业务状态，由 `update` 按消息更新。
#[derive(Clone)]
pub struct EditorState {
    /// 标题单行句柄。
    pub title: TextInputState,
    /// 正文多行句柄（大文本，AutoGrow 6..14 行）。
    pub body: TextInputState,
    /// 只读预览多行句柄（随正文同步，用户不可编辑）。
    pub preview: TextInputState,
    /// 禁用草稿多行句柄（不接受编辑，仅展示）。
    pub disabled_note: TextInputState,
    /// 底部备注单行句柄（页面底部的短文本，验证滚动区域内焦点滚入）。
    pub note: TextInputState,
    /// 页面滚动句柄（根纵向 `ScrollArea`）。
    pub scroll: ScrollState,
    /// 正文错误（非空即 invalid；`None` 表示通过校验）。
    pub body_error: Option<String>,
    /// 已提交文本变化次数（`on_change` 计数，含载入/清空与撤销/粘贴）。
    pub edits: u32,
    /// 成功提交次数。
    pub submitted: u32,
    /// 当前状态文本（`semantic_live(Polite)` 公告）。
    pub status: String,
    /// 事件日志（测试读回；UI 不展示）。
    pub log: Vec<&'static str>,
}

impl EditorState {
    /// 初始状态：标题「秋日手记」、短篇中文正文、同步的只读预览、禁用草稿与初始状态文本。
    #[must_use]
    pub fn new() -> Self {
        let title = TextInputState::single_line();
        title.set_text(EDITOR_TITLE);
        let body = TextInputState::multiline();
        body.set_text(EDITOR_INITIAL_TEXT);
        let preview = TextInputState::multiline();
        preview.set_text(EDITOR_INITIAL_TEXT);
        let disabled_note = TextInputState::multiline();
        disabled_note.set_text(EDITOR_DISABLED_NOTE);
        let note = TextInputState::single_line();
        note.set_text(EDITOR_NOTE_TEXT);
        Self {
            title,
            body,
            preview,
            disabled_note,
            note,
            scroll: ScrollState::new(),
            body_error: None,
            edits: 0,
            submitted: 0,
            status: "草稿已就绪".to_owned(),
            log: Vec::new(),
        }
    }

    /// 校验正文：空/仅空白 → 必填错误；字符数超过 [`MAX_EDITOR_CHARS`] → 上限错误；否则通过。
    ///
    /// # Errors
    ///
    /// 返回可读中文错误（写入 `body_error` 并作为字段错误文案显示）。
    pub fn validate_body(&self) -> Result<(), String> {
        let text = self.body.text();
        let chars = text.chars().count();
        if text.trim().is_empty() {
            return Err("正文不能为空（至少输入 1 个字）".to_owned());
        }
        if chars > MAX_EDITOR_CHARS {
            return Err(format!(
                "正文超出上限（{chars} 字 > {MAX_EDITOR_CHARS} 字）"
            ));
        }
        Ok(())
    }

    /// 正文字符数（`char` 计数）。
    #[must_use]
    pub fn body_chars(&self) -> usize {
        self.body.text().chars().count()
    }

    /// 正文行数（空文本为 0；按 `lines()` 计数，不把末尾换行算作额外一行）。
    #[must_use]
    pub fn body_lines(&self) -> usize {
        self.body.text().lines().count()
    }
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

/// 编辑器样例的消息：回调均为无载荷动作，应用在 `update` 里读共享句柄并写回业务状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorMsg {
    /// 标题已提交文本变化（`TextField::on_change`）。
    TitleChanged,
    /// 正文已提交文本变化（`TextArea::on_change`，含键入/粘贴/撤销/多行 Enter/IME 提交）。
    BodyChanged,
    /// 正文主修饰键+Enter 显式提交（`TextArea::on_submit`）。
    BodySubmitted,
    /// 「载入长文」按钮：把正文替换为 [`EDITOR_LONG_TEXT`] 并同步预览。
    LoadLong,
    /// 「清空」按钮：把正文替换为空串（`replace_text_with_history`，可撤销）并同步预览。
    Clear,
    /// 「提交」按钮：校验正文并更新状态/提交次数。
    Submit,
    /// 底部备注变化（`TextField::on_change`，只记日志）。
    NoteChanged,
}

/// 把正文已提交文本同步到只读预览句柄（程序化 `set_text`：清空撤销历史、光标放末尾、不发 `on_change`）。
fn sync_preview(state: &EditorState) {
    state.preview.set_text(state.body.text());
}

/// 提交校验：通过则清错误、提交次数 +1、状态写「已提交 N 字」；失败写错误与「校验失败」状态。
fn submit(state: &mut EditorState, tag: &'static str) {
    state.log.push(tag);
    match state.validate_body() {
        Ok(()) => {
            state.body_error = None;
            state.submitted += 1;
            state.status = format!("已提交 {} 字", state.body_chars());
        }
        Err(error) => {
            state.body_error = Some(error);
            "校验失败：请修正正文".clone_into(&mut state.status);
        }
    }
}

/// 更新函数（`ViewHost`/`ViewSession` 的 `update`）：只改父层状态与共享句柄，不布局、不绘制。
#[allow(clippy::needless_pass_by_value)] // ViewHost/ViewSession 的 update 签名按值接收消息（无载荷枚举）。
pub fn update(state: &mut EditorState, message: EditorMsg, _sender: &MessageSender<EditorMsg>) {
    match message {
        EditorMsg::TitleChanged => {
            state.log.push("title-change");
            state.status = format!("标题已修改（{} 字）", state.title.text().chars().count());
        }
        EditorMsg::BodyChanged => {
            state.log.push("body-change");
            state.edits += 1;
            sync_preview(state);
            // 仅在错误已显示时实时复验：修正后错误随下一次输入消失，未出错时不打扰。
            if state.body_error.is_some() {
                state.body_error = state.validate_body().err();
            }
            state.status = format!(
                "正在编辑（{} 字 / {} 行）",
                state.body_chars(),
                state.body_lines()
            );
        }
        EditorMsg::BodySubmitted => submit(state, "body-submit"),
        EditorMsg::LoadLong => {
            state.log.push("load-long");
            state.body.set_text(EDITOR_LONG_TEXT);
            sync_preview(state);
            state.edits += 1;
            state.body_error = None;
            state.status = format!("已载入长文（{} 字）", state.body_chars());
        }
        EditorMsg::Clear => {
            state.log.push("clear");
            state.body.replace_text_with_history("");
            sync_preview(state);
            state.edits += 1;
            "正文已清空".clone_into(&mut state.status);
        }
        EditorMsg::Submit => submit(state, "submit"),
        EditorMsg::NoteChanged => {
            state.log.push("note-change");
        }
    }
}

/// 视图函数：根为填满视口的纵向 `ScrollArea`，内容按「标题 → 正文 → 按钮行 → 计数/状态 → 只读预览 →
/// 禁用草稿」纵向排列（宽 Fill、间距 `space.4`）。
#[must_use]
pub fn view(state: &EditorState) -> Element<EditorMsg> {
    let counter = format!(
        "已输入 {} 字 · {} 行 · 修改 {} 次 · 已提交 {} 次",
        state.body_chars(),
        state.body_lines(),
        state.edits,
        state.submitted
    );
    let content = VStack::<EditorMsg>::new()
        .gap(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::heading("长文编辑"))
        .child(
            Text::body(
                "大文本与中文编辑样例：多行 TextArea、长中文、滚动、只读/禁用、错误校验与缩放。",
            )
            .tone(TextTone::Secondary),
        )
        .child(
            TextField::new("标题", state.title.clone())
                .required(true)
                .placeholder("给文稿起个标题")
                .description("标签点击会把焦点交给输入框。")
                .on_change(EditorMsg::TitleChanged),
        )
        .child(
            TextArea::new("正文", state.body.clone())
                .required(true)
                .description("支持中文与多行；Enter 换行，Ctrl+Enter 提交。")
                .placeholder("开始书写…")
                .error(state.body_error.clone())
                .height(TextAreaHeight::auto_grow(6, 14))
                .on_change(EditorMsg::BodyChanged)
                .on_submit(EditorMsg::BodySubmitted),
        )
        .child(
            HStack::<EditorMsg>::new()
                .gap(tokens::SPACE_3)
                .child(Button::secondary("载入长文").on_press(EditorMsg::LoadLong))
                .child(Button::secondary("清空").on_press(EditorMsg::Clear))
                .child(Button::primary("提交").on_press(EditorMsg::Submit)),
        )
        .child(Element::from(
            Text::caption(counter).tone(TextTone::Secondary),
        ))
        .child(
            Element::from(Text::caption(state.status.clone()).tone(TextTone::Secondary))
                .semantic_live(Live::Polite),
        )
        .child(
            TextArea::new("只读预览", state.preview.clone())
                .description("只读：可聚焦、选择与复制，不修改文本、不发 on_change。")
                .read_only(true)
                .height(TextAreaHeight::rows(12)),
        )
        .child(
            TextArea::new("禁用草稿", state.disabled_note.clone())
                .description("禁用时保留说明，错误不显示。")
                .error(Some("禁用时不应显示这条错误".to_owned()))
                .disabled(true)
                .height(TextAreaHeight::rows(3)),
        )
        .child(
            TextField::new("备注", state.note.clone())
                .description("尾注：单行短文本，位于页面底部，用于验证滚动区域内的焦点滚入。")
                .placeholder("给编辑留一句话")
                .on_change(EditorMsg::NoteChanged),
        );
    ScrollArea::<EditorMsg>::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// 初始状态：预览与正文一致、无错误、未提交；初始短篇在字数上限内。
    #[test]
    fn initial_state_is_consistent_and_within_limit() {
        let state = EditorState::new();
        assert_eq!(state.title.text(), EDITOR_TITLE);
        assert_eq!(state.body.text(), EDITOR_INITIAL_TEXT);
        assert_eq!(state.preview.text(), EDITOR_INITIAL_TEXT);
        assert_eq!(state.disabled_note.text(), EDITOR_DISABLED_NOTE);
        assert_eq!(state.note.text(), EDITOR_NOTE_TEXT);
        assert_eq!(state.body_error, None);
        assert_eq!(state.edits, 0);
        assert_eq!(state.submitted, 0);
        assert!(state.validate_body().is_ok());
        assert!(state.body_chars() <= MAX_EDITOR_CHARS);
        assert!(state.body_lines() >= 2, "初始正文含换行");
    }

    /// 校验：空/仅空白报必填；超上限报字数（含实际计数）；长文样例在限制内。
    #[test]
    fn validation_rules_cover_empty_over_limit_and_long_sample() {
        let state = EditorState::new();
        state.body.set_text("   \n  ");
        let empty = state.validate_body().expect_err("空正文必须报必填");
        assert!(empty.contains("正文不能为空"), "{empty}");
        state.body.set_text("字".repeat(MAX_EDITOR_CHARS + 7));
        let over = state.validate_body().expect_err("超上限必须报错");
        assert!(
            over.contains("正文超出上限") && over.contains(&format!("{} 字", MAX_EDITOR_CHARS + 7)),
            "{over}"
        );
        state.body.set_text(EDITOR_LONG_TEXT);
        assert!(state.validate_body().is_ok(), "长文样例应在字数上限内");
        assert!(
            state.body_lines() > 14,
            "长文样例行数应超过 AutoGrow 上限 14 行"
        );
        // 恰好等于上限通过；上限 +1 拒绝。
        state.body.set_text("字".repeat(MAX_EDITOR_CHARS));
        assert!(state.validate_body().is_ok());
        state.body.set_text("字".repeat(MAX_EDITOR_CHARS + 1));
        assert!(state.validate_body().is_err());
    }

    /// 行数计数：空文本 0 行，末尾换行不额外计一行，多行按 `lines()` 计数。
    #[test]
    fn line_count_matches_lines_semantics() {
        let state = EditorState::new();
        state.body.set_text("");
        assert_eq!(state.body_lines(), 0);
        state.body.set_text("一\n二\n三\n");
        assert_eq!(state.body_lines(), 3, "末尾换行不多算一行");
        state.body.set_text("一\n\n三");
        assert_eq!(state.body_lines(), 3, "中间空行计入行数");
    }
}
