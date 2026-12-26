//! 输入内核探针：在 TestDispatcher + 真实 DirectWrite 文本系统下，驱动 gpui 官方 input 示例的
//! `TextInput` 视图，验证键盘打字/退格/选区/剪贴板动作与 `EntityInputHandler` 的 IME 组字序列。
//!
//! 注意：这里直接调用 `EntityInputHandler` 的方法模拟 Windows IME 消息处理器会调的同一组合约
//! （gpui_platform_windows/src/events.rs::handle_ime_composition_inner），不是真实微软拼音；
//! 真实 IME 仍需人工用 `input_live` 验证。撤销/重做在 gpui 0.3.0 与官方示例中都不存在。

use gpui::{
    App, ClipboardItem, EntityInputHandler as _, Focusable, TestAppContext, TestDispatcher,
    VisualTestContext,
};
use gpui_platform::current_platform;
use gpui_precheck::input_example::{TextInput, bind_keys};
use serde_json::json;

fn test_context(seed: u64) -> TestAppContext {
    let platform = current_platform(false);
    let text_system = platform.text_system();
    TestAppContext::build_with_text_system(
        TestDispatcher::new(seed),
        Some("gpui-precheck-input"),
        text_system,
    )
}

fn snapshot(view: &gpui::Entity<TextInput>, cx: &mut VisualTestContext) -> serde_json::Value {
    let (content, selected, marked) = view.read_with(cx, |input, _| {
        (
            input.probe_content(),
            input.probe_selected_range(),
            input.probe_marked_range(),
        )
    });
    json!({ "content": content, "selected_range_utf8": [selected.start, selected.end], "marked_range_utf8": marked.map(|m| [m.start, m.end]) })
}

fn main() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| gpui_precheck::load_fixed_font(cx))?;
    app.update(|cx: &mut App| bind_keys(cx));
    let (view, vcx) = app.add_window_view(|window, cx| {
        let input = TextInput::new_for_probe(cx);
        window.focus(&input.focus_handle(cx), cx);
        input
    });
    vcx.run_until_parked();

    let mut steps = Vec::new();
    steps.push(json!({ "step": "initial", "state": snapshot(&view, vcx) }));

    // 1) 逐字符键入（经 window.dispatch_keystroke → 平台输入处理 → EntityInputHandler::replace_text_in_range）
    vcx.simulate_input("abc");
    steps.push(json!({ "step": "simulate_input_abc", "state": snapshot(&view, vcx) }));

    // 2) 方向键 + 退格
    vcx.simulate_keystrokes("left left backspace");
    steps.push(json!({ "step": "left_left_backspace", "state": snapshot(&view, vcx) }));

    // 3) 全选 + 复制到（模拟）剪贴板
    vcx.simulate_keystrokes("ctrl-a");
    steps.push(json!({ "step": "ctrl_a_select_all", "state": snapshot(&view, vcx) }));
    vcx.simulate_keystrokes("ctrl-c");
    let copied = vcx.read_from_clipboard().and_then(|item| item.text());
    steps
        .push(json!({ "step": "ctrl_c_copy", "clipboard": copied, "state": snapshot(&view, vcx) }));

    // 4) 写入模拟剪贴板后粘贴（end 把光标移到末尾）
    vcx.write_to_clipboard(ClipboardItem::new_string("【剪贴板中文】".to_string()));
    vcx.simulate_keystrokes("right ctrl-v");
    steps.push(json!({ "step": "write_clipboard_then_ctrl_v", "state": snapshot(&view, vcx) }));

    // 5) 剪切
    vcx.simulate_keystrokes("ctrl-a ctrl-x");
    let cut = vcx.read_from_clipboard().and_then(|item| item.text());
    steps.push(
        json!({ "step": "ctrl_a_ctrl_x_cut", "clipboard": cut, "state": snapshot(&view, vcx) }),
    );

    // 6) IME 组字序列：Windows 后端的 handle_ime_composition_inner 会调用
    //    replace_and_mark_text_in_range（GCS_COMPSTR）与 replace_text_in_range（GCS_RESULTSTR）。
    view.update_in(vcx, |input, window, cx| {
        input.replace_text_in_range(None, "A", window, cx);
    });
    view.update_in(vcx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
    });
    steps.push(json!({ "step": "ime_composition_ni", "state": snapshot(&view, vcx) }));
    view.update_in(vcx, |input, window, cx| {
        input.replace_and_mark_text_in_range(None, "你", Some(1..1), window, cx);
    });
    steps.push(json!({ "step": "ime_composition_ni_to_ni3", "state": snapshot(&view, vcx) }));
    view.update_in(vcx, |input, window, cx| {
        input.replace_text_in_range(None, "你好", window, cx);
    });
    steps.push(json!({ "step": "ime_commit_result_nihao", "state": snapshot(&view, vcx) }));

    // 7) 平台会查询的 UTF-16 范围：选区、组字范围、文本长度、按范围取文本。
    let (sel, marked, text_len, text_range) = view.update_in(vcx, |input, window, cx| {
        use gpui::EntityInputHandler as _;
        let sel = input
            .selected_text_range(false, window, cx)
            .map(|s| [s.range.start, s.range.end]);
        let marked = input
            .marked_text_range(window, cx)
            .map(|r| [r.start, r.end]);
        let len = input.text_length_utf16(window, cx);
        let mut actual = None;
        let text = input.text_for_range(0..len.unwrap_or(0), &mut actual, window, cx);
        (sel, marked, len, (text, actual))
    });

    // 8) 中文经模拟键入不可靠（Keystroke 解析按 ASCII 键），改用 EntityInputHandler 直接替换中文。
    view.update_in(vcx, |input, window, cx| {
        input.replace_text_in_range(Some(0..0), "汉字", window, cx);
    });
    steps.push(json!({ "step": "replace_text_chinese_direct", "state": snapshot(&view, vcx) }));

    let report = json!({
        "note": "剪贴板为 TestPlatform 的模拟剪贴板；IME 组字通过 EntityInputHandler 合约直接驱动；不代表真实微软拼音端到端验证。",
        "steps": steps,
        "utf16_platform_queries": { "selected_range_utf16": sel, "marked_range_utf16": marked, "text_length_utf16": text_len, "text_for_whole_document": text_range },
        "undo_redo_in_gpui_core": false,
        "undo_redo_in_official_input_example": false,
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    let path = gpui_precheck::evidence_dir("analysis").join("input-probe.json");
    std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap())?;
    println!("wrote {}", path.display());
    Ok(())
}
