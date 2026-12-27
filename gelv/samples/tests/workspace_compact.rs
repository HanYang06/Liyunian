//! 工作区样例的 Compact（单栏 `Tabs`）真实窗口测试（`samples::workspace`，Light + 有效 UiScale 3.0）：
//! 系统缩放 125% × UiScale 3.0 → 可用宽 1280/(3.0/1.25) ≈ 533dp（< 640dp 断点 → Compact；3.0 是测试专用缩放，
//! `UiScale::new` 只拒绝非正/非有限值；产品 100–200% 缩放对应 1600–800dp，只落 Expanded/Medium，见 workspace_scale.rs）。
//! 验证：Compact 只挂载单栏 `Tabs`（无导航 `ListRow`、无分隔条、无详情动作），点击标签切换面板且只挂载选中面板；
//! 物理像素 = dp × 3.0，点击坐标按 dp 换算。一个测试二进制只启动一次 GPUI 应用。
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_samples::samples::workspace::{
    self, WorkspaceEvent, WorkspaceMsg, WorkspacePanel, WorkspaceState,
};
use gelv_theme::ThemeProfile;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

const UI_SCALE: f64 = 3.0;

fn semantics(capture: &ViewCapture) -> &Snapshot {
    capture.semantics.as_ref().expect("样例应有语义快照")
}

fn find<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> Option<&'a NodeSnapshot> {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
}

fn count(snapshot: &Snapshot, role: Role, name: &str) -> usize {
    snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == role && node.name.as_deref() == Some(name))
        .count()
}

fn node<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    find(snapshot, role, name).unwrap_or_else(|| {
        panic!(
            "语义树缺少 {role:?} \"{name}\"；现有节点: {:?}",
            snapshot
                .nodes()
                .iter()
                .map(|node| (node.role, node.name.clone()))
                .collect::<Vec<_>>()
        )
    })
}

fn bounds(node: &NodeSnapshot, what: &str) -> PixelBounds {
    node.bounds
        .unwrap_or_else(|| panic!("{what} 应有语义 bounds"))
}

/// 语义 bounds（物理像素）→ 点击坐标（dp）：物理像素 = dp × UiScale。
fn center_dp(bounds: PixelBounds) -> (f64, f64) {
    (
        (bounds.x + bounds.width / 2.0) / UI_SCALE,
        (bounds.y + bounds.height / 2.0) / UI_SCALE,
    )
}

#[test]
fn workspace_light_300_percent_compact_tabs_switch_panels() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实浅色主题");
    let ui_scale = UiScale::new(3.0).expect("测试专用缩放 3.0（UiScale::new 不限制上限）");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        ui_scale,
        ReducedMotion::Full,
        Arc::clone(&clock),
        WorkspaceState::default(),
        workspace::view,
        |state: &mut WorkspaceState,
         message: WorkspaceMsg,
         _sender: &MessageSender<WorkspaceMsg>| {
            workspace::update(state, message);
        },
    )
    .expect("工作区样例（Light@300%）应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    let tab_x;
    {
        let snapshot = semantics(&initial);
        assert_eq!(initial.geometry.ui_scale(), 3.0);
        // 533dp 可用宽 → Compact：单栏 Tabs；不挂载导航 ListRow、分隔条与详情栏。
        assert!(
            find(snapshot, Role::ListItem, "收件箱").is_none(),
            "Compact 不挂载导航 ListRow"
        );
        assert!(find(snapshot, Role::Separator, "调整导航栏宽度").is_none());
        assert!(find(snapshot, Role::Separator, "调整详情栏宽度").is_none());
        assert!(find(snapshot, Role::Button, "转发").is_none());
        assert!(find(snapshot, Role::Button, "回复").is_none());
        node(snapshot, Role::TabList, "工作区面板");
        assert_eq!(
            node(snapshot, Role::Tab, "收件箱").states.selected,
            Some(true)
        );
        assert_eq!(
            node(snapshot, Role::Tab, "提醒").states.selected,
            Some(false)
        );
        node(snapshot, Role::Tab, "待办");
        // 收件箱面板内容（选中标签面板）：标题与邮件行。
        node(snapshot, Role::Text, "收件箱");
        assert_eq!(count(snapshot, Role::ListItem, "发布检查清单"), 1);
        // 标签条在窗口上部（物理像素 y < 200），内容标题在它下面。
        let tab_b = bounds(node(snapshot, Role::Tab, "收件箱"), "收件箱标签");
        let title_b = bounds(node(snapshot, Role::Text, "收件箱"), "收件箱标题");
        assert!(
            tab_b.y < title_b.y,
            "标签条在面板内容上方：{tab_b:?} vs {title_b:?}"
        );
        tab_x = center_dp(bounds(node(snapshot, Role::Tab, "提醒"), "提醒标签"));
    }

    // 点击「提醒」标签 → Tabs 切换：只挂载选中标签的面板（邮件行消失），事件日志记录 Panel(Reminders)。
    session
        .run_script(&InputScript::new().click(tab_x.0, tab_x.1))
        .expect("点击 提醒 标签");
    assert_eq!(session.state().panel, WorkspacePanel::Reminders);
    assert_eq!(
        session.state().log,
        vec![WorkspaceEvent::Panel(WorkspacePanel::Reminders)]
    );
    let reminders = session.capture().expect("提醒标签捕获");
    assert!(
        testing::diff_images(&initial.image, &reminders.image).diff_pixels > 0,
        "切换标签后面板画面变化"
    );
    {
        let snapshot = semantics(&reminders);
        assert_eq!(
            node(snapshot, Role::Tab, "提醒").states.selected,
            Some(true)
        );
        assert_eq!(
            node(snapshot, Role::Tab, "收件箱").states.selected,
            Some(false)
        );
        node(snapshot, Role::Text, "团队站会");
        node(snapshot, Role::Text, "提醒");
        assert_eq!(
            count(snapshot, Role::ListItem, "发布检查清单"),
            0,
            "Tabs 只挂载选中标签的面板"
        );
    }

    // 点击「待办」标签 → 待办卡片；点击 primary「新建待办」→ 事件 + 表面色。
    let (tx, ty) = {
        let snapshot = semantics(&reminders);
        center_dp(bounds(node(snapshot, Role::Tab, "待办"), "待办标签"))
    };
    session
        .run_script(&InputScript::new().click(tx, ty))
        .expect("点击 待办 标签");
    assert_eq!(session.state().panel, WorkspacePanel::Todos);
    let todos = session.capture().expect("待办标签捕获");
    let (rx, ry) = {
        let snapshot = semantics(&todos);
        node(snapshot, Role::Text, "今日待办");
        // 待办卡片动作：新建待办（primary Button）与搜索待办（IconButton）存在。
        node(snapshot, Role::Button, "新建待办");
        node(snapshot, Role::Button, "搜索待办");
        // 3.0 是测试专用缩放：视口高度只有约 333dp，待办卡片底部动作行会溢出到视口外（语义仍存在但无 bounds，
        // 不在此处点击）；改点固定在面板头的「刷新」按钮（Button 动作 + 事件日志），Button 的主色/尺寸像素
        // 已在 workspace.rs（Light@1.0）与 workspace_scale.rs（Dark@2.0）覆盖。
        let refresh = node(snapshot, Role::Button, "刷新");
        center_dp(bounds(refresh, "刷新按钮"))
    };
    session
        .run_script(&InputScript::new().click(rx, ry))
        .expect("点击 刷新");
    assert_eq!(
        session.state().log.last().copied(),
        Some(WorkspaceEvent::Refresh)
    );
    // 刷新消息后 rebuilt：仍处于待办标签（Tabs selected = 待办）。
    let after = session.capture().expect("刷新后捕获");
    let snapshot = semantics(&after);
    assert_eq!(
        node(snapshot, Role::Tab, "待办").states.selected,
        Some(true)
    );
}
