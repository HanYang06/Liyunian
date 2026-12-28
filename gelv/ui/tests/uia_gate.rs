//! 真实 Windows UIA 读回冒烟（门禁脚手架，`#[ignore]`）：打开一个带标题/正文/按钮/复选框/文本输入/
//! 禁用按钮的 `ViewSession` 窗口，运行 `scripts/uia/uia_readback.ps1` 用系统 `UIAutomationClient` 读取 UIA 树、
//! 执行 Focus/Toggle/Invoke/SetValue，并把 JSON 报告写到 `target/gelv-ui-gate/uia-report.json`；本测试断言
//! 名称/角色/状态与动作结果，读回不到 Edit 节点时把 `text_input_semantics=pending` 记入摘要而不误报。
//!
//! 运行（桌面 Windows，需 powershell.exe 的 UIAutomationClient；普通 `cargo test` 自动跳过）：
//! `cargo test -p gelv-ui --test uia_gate --features test-support --locked -- --ignored --nocapture`
//!
//! GPUI 0.3.0 只在 `window.is_a11y_active()`（UIA 客户端连接）时构建 AccessKit 树，且窗口需再刷新一帧才会把
//! 合成节点送进平台树；本测试在脚本运行期间持续 `send(Msg::Tick)` + `capture()` 驱动帧。合成节点不能成为
//! GPUI 焦点，`TreeUpdate.focus` 只跟随根 div，因此 UIA 焦点读回与格律 `Snapshot.focus` 的差异记录在
//! `docs/notes/2026-12-27/2026-12-27-a11y-gate.md`；Narrator 人工门禁仍需人工执行同一清单。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::fs::File;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Role, ToggleState};
use gelv_ui::testing::{self, ViewSession};
use gelv_ui::{
    Box, Element, HStack, ManualClock, MessageSender, Pressable, SizeRule, Text, TextInput,
    TextInputState, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone)]
struct GateState {
    count: u32,
    enabled: bool,
    input: TextInputState,
    log: Vec<String>,
}

impl Default for GateState {
    fn default() -> Self {
        Self {
            count: 0,
            enabled: false,
            input: TextInputState::single_line(),
            log: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    Toggle,
    Changed,
    Tick,
}

fn update(state: &mut GateState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push("inc".to_owned());
        }
        Msg::Toggle => {
            state.enabled = !state.enabled;
            state.log.push("toggle".to_owned());
        }
        Msg::Changed => state.log.push("changed".to_owned()),
        Msg::Tick => {}
    }
}

fn button(label: &str, id: &str, message: Msg, disabled: bool) -> Element<Msg> {
    Element::from(
        Pressable::new(|_| {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .background(tokens::BG_SURFACE),
            )
        })
        .role(Role::Button)
        .name(label)
        .semantic_id(id)
        .disabled(disabled)
        .on_press(message),
    )
}

fn view(state: &GateState) -> Element<Msg> {
    let heading: Element<Msg> = Text::heading("无障碍门禁").into();
    let count: Element<Msg> =
        Element::from(Text::body(format!("计数：{}", state.count))).semantic_id("count-text");
    let label: Element<Msg> = Element::from(Text::body("姓名")).semantic_id("name-label");
    let input: Element<Msg> = TextInput::new(state.input.clone())
        .placeholder("请输入姓名")
        .semantic_id("name")
        .labelled_by("name-label")
        .on_change(Msg::Changed)
        .into();
    let increase = button("增加", "inc", Msg::Inc, false);
    let toggle = Element::from(
        Pressable::new(|_| {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .background(tokens::BG_SURFACE),
            )
        })
        .role(Role::CheckBox)
        .name("启用")
        .semantic_id("toggle")
        .checked(ToggleState::from(state.enabled))
        .on_press(Msg::Toggle),
    );
    let disabled = button("禁用按钮", "disabled", Msg::Inc, true);
    let row = HStack::new()
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(increase)
        .child(toggle)
        .child(disabled);
    let stack = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(heading)
        .child(count)
        .child(row)
        .child(label)
        .child(input);
    Element::from(stack)
}

/// 在 UIA 报告里按名称找节点。
fn node_named<'a>(nodes: &'a [serde_json::Value], name: &str) -> Option<&'a serde_json::Value> {
    nodes
        .iter()
        .find(|node| node.get("name").and_then(serde_json::Value::as_str) == Some(name))
}

/// 读取节点的 ControlType（UIA 程序名，如 `ControlType.Button`）。
fn control_type(node: &serde_json::Value) -> &str {
    node.get("control_type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
}

/// 读取报告里的动作结果（按 action 找第一条）。
fn action_outcome<'a>(report: &'a serde_json::Value, action: &str) -> Option<&'a str> {
    report
        .get("actions")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .find(|entry| entry.get("action").and_then(serde_json::Value::as_str) == Some(action))
        .and_then(|entry| entry.get("outcome").and_then(serde_json::Value::as_str))
}

#[test]
#[ignore = "真实 UIA/Narrator 门禁：需要桌面 Windows 与 powershell.exe UIAutomationClient（-- --ignored --nocapture）"]
fn uia_real_readback_smoke_names_roles_states_actions_and_set_value() {
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        GateState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    let _ = session.capture().expect("初始捕获");
    let root = repo_root();
    let script = root.join("scripts/uia/uia_readback.ps1");
    assert!(script.is_file(), "缺少 UIA 脚本：{}", script.display());
    let out_dir = root.join("target/gelv-ui-gate");
    std::fs::create_dir_all(&out_dir).expect("创建门禁产物目录");
    let report_path = out_dir.join("uia-report.json");
    let _ = std::fs::remove_file(&report_path);
    let stdout_log = File::create(out_dir.join("uia-stdout.log")).expect("stdout 日志");
    let stderr_log = File::create(out_dir.join("uia-stderr.log")).expect("stderr 日志");
    let pid = std::process::id().to_string();
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-ProcessId")
        .arg(&pid)
        .arg("-OutputPath")
        .arg(&report_path)
        .arg("-FocusName")
        .arg("启用")
        .arg("-ToggleName")
        .arg("启用")
        .arg("-InvokeName")
        .arg("增加")
        .arg("-SetValueName")
        .arg("姓名")
        .arg("-SetValueText")
        .arg("张三")
        .arg("-TimeoutSeconds")
        .arg("25")
        .stdout(Stdio::from(stdout_log))
        .stderr(Stdio::from(stderr_log))
        .spawn()
        .expect("启动 powershell.exe UIA 读回脚本");
    // 脚本运行期间持续驱动帧：GPUI 只有在 UIA 客户端连接后的下一帧才把合成节点送进 AccessKit。
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("等待 UIA 脚本") {
            break status;
        }
        if started.elapsed() > Duration::from_secs(40) {
            let _ = child.kill();
            panic!("UIA 脚本超时（>40s）");
        }
        session.sender().send(Msg::Tick);
        let _ = session.capture();
        std::thread::sleep(Duration::from_millis(350));
    };
    let stderr_text = std::fs::read_to_string(out_dir.join("uia-stderr.log")).unwrap_or_default();
    assert!(
        status.success(),
        "UIA 脚本退出失败（{:?}）：{stderr_text}",
        status.code()
    );
    let report_text = std::fs::read_to_string(&report_path).expect("UIA 报告 JSON");
    let report: serde_json::Value =
        serde_json::from_str(&report_text).expect("UIA 报告必须是合法 JSON");
    assert!(
        report
            .get("window_found")
            .and_then(serde_json::Value::as_bool)
            == Some(true),
        "UIA 未找到测试进程窗口：{report_text}"
    );
    let nodes = report
        .get("nodes")
        .and_then(serde_json::Value::as_array)
        .expect("报告 nodes 数组");
    let node_count = nodes.len();
    let mut summary = Vec::new();
    summary.push(format!("uia_report={}", report_path.display()));
    summary.push(format!("node_count={node_count}"));
    assert!(
        node_count > 1,
        "UIA 树未就绪（仅窗口节点）：确认存在桌面会话且窗口已获焦点/已发送帧；报告：{report_text}"
    );
    let increase =
        node_named(nodes, "增加").unwrap_or_else(|| panic!("UIA 缺少按钮「增加」：{report_text}"));
    assert!(
        control_type(increase).contains("Button"),
        "「增加」应为 Button：{}",
        control_type(increase)
    );
    let enable = node_named(nodes, "启用").expect("UIA 缺少复选框「启用」");
    assert!(
        control_type(enable).contains("CheckBox"),
        "「启用」应为 CheckBox：{}",
        control_type(enable)
    );
    let disabled = node_named(nodes, "禁用按钮").expect("UIA 缺少禁用按钮");
    assert_eq!(
        disabled
            .get("is_enabled")
            .and_then(serde_json::Value::as_bool),
        Some(false),
        "禁用按钮应暴露 IsEnabled=false"
    );
    assert!(
        node_named(nodes, "无障碍门禁").is_some(),
        "静态 Heading 文本应进入 UIA 树"
    );
    assert!(
        node_named(nodes, "计数：0").is_some(),
        "静态 Text 节点应进入 UIA 树"
    );
    summary.push(format!(
        "invoke_outcome={}",
        action_outcome(&report, "invoke").unwrap_or("missing")
    ));
    summary.push(format!(
        "toggle_outcome={}",
        action_outcome(&report, "toggle").unwrap_or("missing")
    ));
    summary.push(format!(
        "set_value_outcome={}",
        action_outcome(&report, "set_value").unwrap_or("missing")
    ));
    assert_eq!(
        action_outcome(&report, "invoke"),
        Some("ok"),
        "UIA Invoke「增加」应成功"
    );
    assert_eq!(
        action_outcome(&report, "toggle"),
        Some("ok"),
        "UIA Toggle「启用」应成功"
    );
    assert_eq!(
        session.state().count,
        1,
        "UIA Invoke 走同一激活入口 → update"
    );
    assert!(
        session.state().enabled,
        "UIA Toggle 走同一激活入口 → update"
    );
    let text_input_present = nodes.iter().any(|node| control_type(node).contains("Edit"));
    if text_input_present {
        assert_eq!(
            action_outcome(&report, "set_value"),
            Some("ok"),
            "存在 Edit 节点时 UIA SetValue 应成功"
        );
        assert_eq!(
            session.state().input.text(),
            "张三",
            "UIA SetValue 写入 TextInputState"
        );
        summary.push("text_input_semantics=present_and_set_value_ok".to_owned());
    } else {
        summary.push(
            "text_input_semantics=pending（主树 TextInput 语义节点消费由 m4-text-followup 接入；当前 UIA 树无 Edit 节点）"
                .to_owned(),
        );
    }
    // 动作后的 UIA 树（脚本延迟后重读）应反映计数文本更新。
    let after = report
        .get("nodes_after")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    summary.push(format!(
        "count_text_after={}",
        node_named(&after, "计数：1").is_some()
    ));
    assert!(
        node_named(&after, "计数：1").is_some(),
        "UIA 动作后重读的树应包含更新后的文本「计数：1」"
    );
    let summary_text = format!("{}\n", summary.join("\n"));
    std::fs::write(out_dir.join("uia-smoke-summary.txt"), &summary_text).expect("写摘要");
    println!("{summary_text}");
}
