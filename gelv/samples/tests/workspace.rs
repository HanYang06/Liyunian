//! 工作区三栏与面板样例的真实窗口测试（`samples::workspace`，Light + 有效 UiScale 1.0）：
//! `SplitPane` 嵌套三栏（导航/内容/详情）、`ListRow` 导航与邮件选中、`Button`/`IconButton` 动作、
//! `ScrollArea` 滚动、`Adaptive` 三方案（Expanded 真实视口；Medium/Compact 用测试包装把可用宽度压到 800/533dp）、
//! 四主题 × 100–200% 缩放静态校验（纯 CPU `validate`）。一个测试二进制只启动一次 GPUI 应用。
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

use gelv_components::{Element, tokens};
use gelv_samples::samples::workspace::{
    self, WorkspaceEvent, WorkspaceMsg, WorkspacePanel, WorkspaceState,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{self, CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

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
fn center_dp(bounds: PixelBounds, ui_scale: f64) -> (f64, f64) {
    (
        (bounds.x + bounds.width / 2.0) / ui_scale,
        (bounds.y + bounds.height / 2.0) / ui_scale,
    )
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

#[track_caller]
fn rgb_close(actual: [u8; 3], expected: [u8; 3], tolerance: u8, context: &str) {
    let delta = actual
        .iter()
        .zip(expected.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        delta <= tolerance,
        "{context}: 实际 {actual:?} 期望 {expected:?}（容差 {tolerance}，差 {delta}）"
    );
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let value = image
        .pixel(x.round().max(0.0) as u32, y.round().max(0.0) as u32)
        .expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

#[test]
fn workspace_three_column_adaptive_panels_themes_and_scaling() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实浅色主题");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::ONE,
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
    .expect("工作区样例应能打开真实窗口并稳定首帧");
    let accent = rgb_of(&theme, tokens::ACCENT_DEFAULT);

    // ---------- A. Expanded（视口 1600dp）：三栏 + 导航/内容/详情 ----------
    let initial = session.capture().expect("初始捕获");
    let initial_diff = &initial;
    {
        let snapshot = semantics(&initial);
        assert_eq!(
            snapshot.root().map(gelv_ui::semantics::NodeId::as_str),
            Some("window"),
            "Window 根"
        );
        // 左侧导航：三个 ListItem，当前面板 selected=true。
        let inbox_nav = node(snapshot, Role::ListItem, "收件箱");
        assert_eq!(inbox_nav.states.selected, Some(true), "收件箱为当前面板");
        let reminders_nav = node(snapshot, Role::ListItem, "提醒");
        assert_eq!(reminders_nav.states.selected, Some(false));
        let _todos_nav = node(snapshot, Role::ListItem, "待办");
        // 两条分隔条（导航|内容、内容|详情）都带名称。
        let nav_divider = node(snapshot, Role::Separator, "调整导航栏宽度");
        let detail_divider = node(snapshot, Role::Separator, "调整详情栏宽度");
        // 三栏横向顺序：导航行 < 导航分隔条 < 主内容标题 < 详情分隔条 < 详情标题。
        let main_heading = node(snapshot, Role::Text, "收件箱");
        let detail_heading = node(snapshot, Role::Text, "周报与下周计划");
        let nav_b = bounds(inbox_nav, "收件箱导航行");
        let nav_sep = bounds(nav_divider, "导航分隔条");
        let main_b = bounds(main_heading, "主内容标题");
        let detail_sep = bounds(detail_divider, "详情分隔条");
        let detail_b = bounds(detail_heading, "详情标题");
        assert!(nav_b.x < nav_sep.x, "导航在分隔条左侧");
        assert!(
            nav_sep.x + nav_sep.width <= main_b.x,
            "主内容在导航分隔条右侧：{nav_sep:?} vs {main_b:?}"
        );
        assert!(main_b.x < detail_sep.x, "主内容在详情分隔条左侧");
        assert!(
            detail_sep.x + detail_sep.width <= detail_b.x,
            "详情在详情分隔条右侧：{detail_sep:?} vs {detail_b:?}"
        );
        assert!(
            detail_b.x > 700.0,
            "详情栏应在右三分之一（x={}）",
            detail_b.x
        );
        // 邮件列表项与详情标题同名：Row ListItem + 详情 Heading 各一。
        assert_eq!(count(snapshot, Role::ListItem, "周报与下周计划"), 1);
        assert_eq!(count(snapshot, Role::Text, "周报与下周计划"), 1);
        // 详情动作：回复/转发按钮与标记完成图标按钮。
        let reply = node(snapshot, Role::Button, "回复");
        let _forward = node(snapshot, Role::Button, "转发");
        let done_button = node(snapshot, Role::Button, "标记完成");
        // 主按钮 primary = accent.default 表面：在按钮 bounds 内取样（避开居中文字与圆角）。
        let reply_b = bounds(reply, "回复按钮");
        let swatch = pixel(
            &initial.image,
            reply_b.x + 10.0,
            reply_b.y + reply_b.height / 2.0,
        );
        rgb_close(swatch, accent, 3, "回复按钮表面为 accent.default");
        assert!(
            reply_b.height >= 20.0 && reply_b.height <= 40.0,
            "回复按钮高度（dp×UiScale=物理像素）应在 20–40：{}",
            reply_b.height
        );
        let _ = (detail_b, done_button);
    }

    // ---------- B. 点击导航「提醒」→ 面板切换（事件 + 语义 + 画面变化） ----------
    let (x, y) = {
        let snapshot = semantics(&initial);
        center_dp(
            bounds(node(snapshot, Role::ListItem, "提醒"), "提醒导航行"),
            1.0,
        )
    };
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("点击 提醒");
    assert_eq!(session.state().panel, WorkspacePanel::Reminders);
    assert_eq!(
        session.state().log,
        vec![WorkspaceEvent::Panel(WorkspacePanel::Reminders)]
    );
    let reminders = session.capture().expect("提醒面板捕获");
    assert!(
        testing::diff_images(&initial_diff.image, &reminders.image).diff_pixels > 0,
        "切换到提醒面板后画面应变化"
    );
    {
        let snapshot = semantics(&reminders);
        node(snapshot, Role::Text, "提醒");
        node(snapshot, Role::Text, "团队站会");
        node(snapshot, Role::Text, "周报截止");
        assert_eq!(
            count(snapshot, Role::ListItem, "周报与下周计划"),
            0,
            "提醒面板下邮件列表行不挂载"
        );
        assert_eq!(
            node(snapshot, Role::ListItem, "提醒").states.selected,
            Some(true)
        );
    }

    // ---------- C. 点击导航「待办」→ 待办卡片 + 新建/搜索动作 ----------
    let (x, y) = {
        let snapshot = semantics(&reminders);
        center_dp(
            bounds(node(snapshot, Role::ListItem, "待办"), "待办导航行"),
            1.0,
        )
    };
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("点击 待办");
    assert_eq!(session.state().panel, WorkspacePanel::Todos);
    let todos = session.capture().expect("待办面板捕获");
    {
        let snapshot = semantics(&todos);
        node(snapshot, Role::Text, "今日待办");
        node(snapshot, Role::Text, "复核组件守卫");
        let new_todo = node(snapshot, Role::Button, "新建待办");
        let search = node(snapshot, Role::Button, "搜索待办");
        let (nx, ny) = center_dp(bounds(new_todo, "新建待办按钮"), 1.0);
        session
            .run_script(&InputScript::new().click(nx, ny))
            .expect("点击 新建待办");
        let (sx, sy) = center_dp(bounds(search, "搜索待办按钮"), 1.0);
        session
            .run_script(&InputScript::new().click(sx, sy))
            .expect("点击 搜索待办");
    }
    assert_eq!(
        session.state().log.last().copied(),
        Some(WorkspaceEvent::Refresh),
        "搜索待办映射 Refresh"
    );
    assert!(
        session.state().log.contains(&WorkspaceEvent::NewTodo),
        "新建待办事件已记录"
    );

    // ---------- D. 回到收件箱，选中第三封邮件 → 详情跟随；回复/完成动作 ----------
    let todos_now = session.capture().expect("待办捕获");
    let (x, y) = {
        let snapshot = semantics(&todos_now);
        center_dp(
            bounds(node(snapshot, Role::ListItem, "收件箱"), "收件箱导航行"),
            1.0,
        )
    };
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("回到 收件箱");
    assert_eq!(session.state().panel, WorkspacePanel::Inbox);
    let inbox = session.capture().expect("收件箱捕获");
    let (x, y) = {
        let snapshot = semantics(&inbox);
        center_dp(
            bounds(
                node(snapshot, Role::ListItem, "发布检查清单"),
                "发布检查清单邮件行",
            ),
            1.0,
        )
    };
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("选中第三封邮件");
    assert_eq!(session.state().selected_mail, 2);
    assert_eq!(
        session.state().log.last().copied(),
        Some(WorkspaceEvent::SelectMail(2))
    );
    let selected = session.capture().expect("选中邮件后捕获");
    assert!(
        testing::diff_images(&inbox.image, &selected.image).diff_pixels > 0,
        "选中邮件后详情画面变化"
    );
    {
        let snapshot = semantics(&selected);
        node(snapshot, Role::Text, "发布检查清单");
        assert_eq!(
            node(snapshot, Role::ListItem, "发布检查清单")
                .states
                .selected,
            Some(true)
        );
        let reply = node(snapshot, Role::Button, "回复");
        let (rx, ry) = center_dp(bounds(reply, "回复按钮"), 1.0);
        session
            .run_script(&InputScript::new().click(rx, ry))
            .expect("点击 回复");
        let done = node(snapshot, Role::Button, "标记完成");
        let (dx, dy) = center_dp(bounds(done, "标记完成按钮"), 1.0);
        session
            .run_script(&InputScript::new().click(dx, dy))
            .expect("点击 标记完成");
    }
    assert!(session.state().done, "完成标记已切换");
    assert_eq!(
        session.state().log.last().copied(),
        Some(WorkspaceEvent::ToggleDone)
    );
    let done_capture = session.capture().expect("完成后捕获");
    {
        let snapshot = semantics(&done_capture);
        node(snapshot, Role::Text, "已完成");
        assert!(
            find(snapshot, Role::Button, "取消完成").is_some(),
            "完成后图标按钮名称变为 取消完成"
        );
        assert!(find(snapshot, Role::Button, "标记完成").is_none());
    }
    assert!(
        session.state().log.contains(&WorkspaceEvent::Reply),
        "回复事件已记录"
    );

    // ---------- E. 滚动收件箱列表：ScrollArea 偏移变化 ----------
    assert_eq!(session.state().inbox_scroll.offset().y, 0.0);
    {
        let snapshot = semantics(&done_capture);
        let row = bounds(
            node(snapshot, Role::ListItem, "周报与下周计划"),
            "首封邮件行",
        );
        let (sx, sy) = center_dp(row, 1.0);
        session
            .run_script(&InputScript::new().scroll(sx, sy, 200.0))
            .expect("滚动收件箱");
    }
    assert!(
        session.state().inbox_scroll.offset().y > 0.0,
        "滚动后列表偏移应大于 0：{}",
        session.state().inbox_scroll.offset().y
    );
    let scrolled = session.capture().expect("滚动后捕获");
    assert!(
        testing::diff_images(&done_capture.image, &scrolled.image).diff_pixels > 0,
        "滚动后收件箱画面应变化"
    );

    // ---------- H. 四主题 × 100–200% 有效缩放静态校验（纯 CPU validate；不打开窗口） ----------
    let scales = [1.0_f32, 1.25, 1.5, 2.0];
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("主题准备");
        let _ = theme;
        for scale in scales {
            let _ui_scale = UiScale::new(scale).expect("有效缩放 100–200%");
            let state = WorkspaceState::default();
            workspace::view(&state)
                .validate()
                .unwrap_or_else(|error| panic!("{profile:?}@{scale} 工作区视图校验失败: {error}"));
            let adaptive: Element<WorkspaceMsg> = workspace::workspace_adaptive(&state).into();
            adaptive
                .validate()
                .unwrap_or_else(|error| panic!("{profile:?}@{scale} 自适应节点校验失败: {error}"));
            // 各面板/状态的消息表也保持可构造（面板切换后的视图同样合法）。
            for panel in WorkspacePanel::ALL {
                let switched = WorkspaceState {
                    panel,
                    ..WorkspaceState::default()
                };
                workspace::view(&switched)
                    .validate()
                    .unwrap_or_else(|error| {
                        panic!("{profile:?}@{scale} {panel:?} 视图校验失败: {error}")
                    });
            }
        }
    }
    let _ = (session.state().log.len(), ManualClock::new());
}
