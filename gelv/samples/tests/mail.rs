//! 邮箱式多栏 + 10k 虚拟列表示例真实窗口测试（`samples::mail`）：三栏布局语义与集合（List 容器总数
//! 10,000、仅实现可见窗口内的 ListItem）、指针选中与未读标记、滚轮滚动（实现窗口回收/重建、选中项保持实现）、
//! 键盘 roving（方向键移动活动项 + Enter 打开活动行；End/Home 在 10k 项上跳到末项/首项并只实现边界窗口）、
//! 阅读栏联动、「更多操作」Menu 浮层（键盘打开→方向键落到「归档」→Enter 归档→Toast→焦点归还触发器→
//! 再开→Esc 关闭）、文件夹切换（归档 24 封）与多栏几何。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_samples::samples::mail::{self, MailFolder, MailState};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn run(session: &mut ViewSession<MailState, mail::MailMsg>, script: &InputScript) {
    session.run_script(script).expect("样例输入脚本执行成功");
}

fn snapshot_of(session: &mut ViewSession<MailState, mail::MailMsg>) -> Snapshot {
    session
        .capture()
        .expect("捕获")
        .semantics
        .expect("运行时语义快照")
}

fn by_name<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "缺少 {role:?} 节点「{name}」；现有名称：{:?}",
                snapshot
                    .nodes()
                    .iter()
                    .filter(|node| node.role == role)
                    .map(|node| node.name.clone())
                    .collect::<Vec<_>>()
            )
        })
}

fn bounds_of(node: &NodeSnapshot) -> PixelBounds {
    node.bounds
        .unwrap_or_else(|| panic!("节点 {:?} 没有 bounds", node.name))
}

fn center(bounds: PixelBounds) -> (f64, f64) {
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<gelv_ui::geometry::Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

fn toast_paths(capture: &ViewCapture) -> Vec<String> {
    capture
        .geometry
        .overlays()
        .iter()
        .map(|overlay| overlay.path.clone())
        .filter(|path| path.starts_with("toast-item:"))
        .collect()
}

fn list_items(snapshot: &Snapshot) -> Vec<&NodeSnapshot> {
    snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == Role::ListItem)
        .collect()
}

#[test]
fn mail_sample_three_columns_virtual_list_scroll_selection_keyboard_and_menu_overlay() {
    mail::reset_toasts();
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        MailState::new(),
        mail::view,
        |state: &mut MailState, message: mail::MailMsg, _sender: &MessageSender<mail::MailMsg>| {
            mail::update(state, message);
        },
    )
    .expect("样例窗口应能打开");
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");
    let initial_snapshot = snapshot_of(&mut session);
    // 三栏语义：侧栏三个文件夹 ListItem、虚拟列表 List 容器（总数 10,000）、阅读栏占位提示。
    for folder in ["收件箱", "已发送", "归档"] {
        let _ = by_name(&initial_snapshot, Role::ListItem, folder);
    }
    let list_node = initial_snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::List)
        .expect("虚拟列表 List 容器");
    assert_eq!(
        list_node.collection,
        Some(gelv_ui::semantics::Collection::container(10_000)),
        "List 容器集合总数为逻辑项数 10,000"
    );
    assert_eq!(session.state().list.item_count(), 10_000, "10k 逻辑项");
    let initial_realized = session.state().list.realized();
    assert_eq!(initial_realized.range().start, 0, "首帧从顶部开始实现");
    assert!(
        initial_realized.range().end < 60,
        "10k 列表首帧只实现可见窗口 ± overscan：{:?}",
        initial_realized.range()
    );
    assert!(
        initial_realized.fixed().is_empty(),
        "初始无活动/固定项：{:?}",
        initial_realized.fixed()
    );
    let items = list_items(&initial_snapshot);
    assert_eq!(
        items.len(),
        3 + initial_realized.range().len(),
        "语义 ListItem = 侧栏 3 个文件夹 + 实现窗口（仅实现可见项；总数 10,000）"
    );
    assert!(
        items.len() < 60,
        "虚拟列表只实现可见窗口（ListItem 数量 {}）",
        items.len()
    );
    assert!(
        initial_snapshot.nodes().iter().any(|node| {
            node.role == Role::Text
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains("从中间列表选择一封邮件"))
        }),
        "阅读栏未选中提示存在"
    );
    // 三栏几何：侧栏三个文件夹行在左、列表行在中间、正文区在右（按语义 bounds 的 x 递增）。
    let inbox_bounds = bounds_of(by_name(&initial_snapshot, Role::ListItem, "收件箱"));
    let row0 = by_name(
        &initial_snapshot,
        Role::ListItem,
        &mail::mail_record(MailFolder::Inbox, 0).subject,
    );
    let row0_bounds = bounds_of(row0);
    assert!(
        row0_bounds.x + 4.0 > inbox_bounds.x + inbox_bounds.width - 1.0,
        "邮件列表列在文件夹侧栏右侧：sidebar={inbox_bounds:?} list={row0_bounds:?}"
    );
    let heading = initial_snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::Text && node.name.as_deref() == Some("邮箱"))
        .expect("侧栏标题");
    assert!(bounds_of(heading).x < row0_bounds.x, "标题在侧栏内");

    // ===== 1) 指针点击选择第 1 封：取消未读、selected_key 同步、阅读栏联动 =====
    let row1_name = mail::mail_record(MailFolder::Inbox, 1).subject;
    let row1_bounds = bounds_of(by_name(&initial_snapshot, Role::ListItem, &row1_name));
    let (rx, ry) = center(row1_bounds);
    run(&mut session, &InputScript::new().click(rx, ry));
    assert_eq!(session.state().selected, Some(1), "点击第 1 封选中");
    assert_eq!(
        session.state().unread_count(MailFolder::Inbox),
        9_999,
        "选中即已读（10,000 → 9,999）"
    );
    assert_eq!(session.state().list.selected_key(), Some(1));
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("select:1")
    );
    let selected_snapshot = snapshot_of(&mut session);
    let row1 = by_name(&selected_snapshot, Role::ListItem, &row1_name);
    assert_eq!(row1.states.selected, Some(true), "选中行语义 selected=true");
    assert!(
        selected_snapshot.nodes().iter().any(|node| {
            node.role == Role::Text
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains(&row1_name))
        }),
        "阅读栏显示选中邮件主题"
    );

    // ===== 2) 键盘 roving：焦点在选中行（指针聚焦）→ ↓ 移动活动项到第 2 行 → Enter 打开（选中） =====
    run(&mut session, &InputScript::new().key("down"));
    run(&mut session, &InputScript::new().key("enter"));
    assert_eq!(session.state().selected, Some(2), "↓ 后 Enter 打开第 2 封");
    assert!(session.state().log.contains(&"select:2".to_owned()));
    assert_eq!(session.state().unread_count(MailFolder::Inbox), 9_998);

    // ===== 3) 滚轮滚动列表：共享滚动偏移变化；选中项保持固定实现（selected_key） =====
    let list_scroll_before = session.state().list.scroll_state().offset().y;
    let (lx, ly) = center(row0_bounds);
    run(&mut session, &InputScript::new().scroll(lx, ly, 300.0));
    let list_scroll_after = session.state().list.scroll_state().offset().y;
    assert!(
        list_scroll_after > list_scroll_before + 100.0,
        "虚拟列表滚轮滚动：before={list_scroll_before} after={list_scroll_after}"
    );
    let scrolled_realized = session.state().list.realized();
    assert!(
        scrolled_realized.range().len() < 60,
        "滚动后仍只实现可见窗口 ± overscan：{:?}",
        scrolled_realized.range()
    );
    let scrolled_snapshot = snapshot_of(&mut session);
    let realized_after = list_items(&scrolled_snapshot);
    assert!(
        realized_after.len() < 60,
        "滚动后语义 ListItem 仍只含实现窗口 + 侧栏（{}）",
        realized_after.len()
    );
    let selected_row = by_name(
        &scrolled_snapshot,
        Role::ListItem,
        &mail::mail_record(MailFolder::Inbox, 2).subject,
    );
    assert_eq!(
        selected_row.states.selected,
        Some(true),
        "滚动后选中行仍语义 selected"
    );
    assert_eq!(session.state().selected, Some(2), "滚动不改选中");

    // ===== 3b) 10k 键盘 roving：End 跳到第 10,000 封（索引 9,999）只实现末尾窗口；Enter 打开；
    //          Home 回顶；↓↓ Enter 回到第 2 封（为后续菜单动作保留选中项）。 =====
    run(&mut session, &InputScript::new().key("end"));
    let _ = session.capture().expect("End 后捕获");
    assert_eq!(
        session.state().list.active_key(),
        Some(9_999),
        "End 移动活动项到末项 9,999"
    );
    let end_realized = session.state().list.realized();
    assert_eq!(
        end_realized.range().end,
        10_000,
        "End 后实现窗口贴底：{:?}",
        end_realized.range()
    );
    assert!(
        end_realized.range().start > 9_000,
        "End 只实现末尾附近窗口：{:?}",
        end_realized.range()
    );
    assert!(
        end_realized.range().len() < 60,
        "End 后仍只实现可见窗口 ± overscan：{:?}",
        end_realized.range()
    );
    let end_snapshot = snapshot_of(&mut session);
    let last_name = mail::mail_record(MailFolder::Inbox, 9_999).subject;
    let last_row = by_name(&end_snapshot, Role::ListItem, &last_name);
    assert_eq!(
        last_row.collection,
        Some(gelv_ui::semantics::Collection::item(10_000, 9_999)),
        "末项语义集合索引为逻辑索引 9,999"
    );
    assert_eq!(
        list_items(&end_snapshot).len(),
        3 + end_realized.range().len() + end_realized.fixed().len(),
        "只实现窗口 + 固定项进入语义树"
    );
    run(&mut session, &InputScript::new().key("enter"));
    let last_snapshot = snapshot_of(&mut session);
    assert_eq!(session.state().selected, Some(9_999), "Enter 打开末项");
    assert_eq!(
        session.state().unread_count(MailFolder::Inbox),
        9_997,
        "末项打开后标已读"
    );
    assert_eq!(session.state().list.selected_key(), Some(9_999));
    assert!(
        session.state().log.contains(&"select:9999".to_owned()),
        "末项打开日志：{:?}",
        session.state().log
    );
    assert!(
        last_snapshot.nodes().iter().any(|node| {
            node.role == Role::Text
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains(&last_name))
        }),
        "阅读栏显示第 10,000 封主题"
    );
    run(&mut session, &InputScript::new().key("home"));
    let _ = session.capture().expect("Home 后捕获");
    assert_eq!(
        session.state().list.active_key(),
        Some(0),
        "Home 回活动项 0"
    );
    let home_realized = session.state().list.realized();
    assert_eq!(
        home_realized.range().start,
        0,
        "Home 后实现窗口回顶：{:?}",
        home_realized.range()
    );
    assert!(
        session.state().list.offset().y.abs() < 0.001,
        "Home 后滚动偏移回顶：{:?}",
        session.state().list.offset()
    );
    run(&mut session, &InputScript::new().key("enter"));
    assert_eq!(session.state().selected, Some(0), "Home 后 Enter 打开首项");
    assert_eq!(
        session.state().unread_count(MailFolder::Inbox),
        9_996,
        "首项打开后标已读"
    );
    assert!(session.state().log.contains(&"select:0".to_owned()));
    run(&mut session, &InputScript::new().key("down"));
    run(&mut session, &InputScript::new().key("down"));
    run(&mut session, &InputScript::new().key("enter"));
    assert_eq!(session.state().selected, Some(2), "↓↓ Enter 回到第 2 封");
    assert_eq!(
        session.state().unread_count(MailFolder::Inbox),
        9_996,
        "第 2 封此前已读，未读数不变"
    );
    let _ = session.capture().expect("回到第 2 封捕获");

    // ===== 4) 回顶后 Tab 到工具栏：Tab 顺序 = 文件夹三行 → 列表 → 回复 → 更多操作；键盘开 Menu =====
    run(&mut session, &InputScript::new().scroll(lx, ly, -300.0));
    // 回到顶部后由列表行开始依次 Tab：列表当前焦点在活动行，Tab → 回复 → 更多操作。
    run(&mut session, &InputScript::new().key("tab"));
    run(&mut session, &InputScript::new().key("tab"));
    run(&mut session, &InputScript::new().key("enter"));
    assert!(
        session.state().menu_open,
        "Enter 激活「更多操作」触发器打开 Menu"
    );
    assert!(
        session.state().log.contains(&"menu:open".to_owned()),
        "菜单打开日志：{:?}",
        session.state().log
    );
    let menu_shown = session.capture().expect("Menu 打开捕获");
    assert!(
        menu_shown
            .geometry
            .overlays()
            .iter()
            .any(|overlay| overlay.path.starts_with("root/")),
        "Menu 宿主条目进入 ViewGeometry::overlays：{:?}",
        menu_shown
            .geometry
            .overlays()
            .iter()
            .map(|overlay| overlay.path.clone())
            .collect::<Vec<_>>()
    );
    // 初始焦点「标为未读」：↓ 跳过禁用？本菜单无禁用项，↓ → 归档；Enter 选择归档 → 关闭菜单 + 成功 Toast。
    run(&mut session, &InputScript::new().key("down"));
    run(&mut session, &InputScript::new().key("enter"));
    assert!(!session.state().menu_open, "选择后父层关闭 Menu");
    assert!(
        session.state().log.contains(&"menu:archive:2".to_owned()),
        "方向键落「归档」Enter 选择：{:?}",
        session.state().log
    );
    let toast_capture = session.capture().expect("归档后捕获");
    assert_eq!(
        toast_paths(&toast_capture),
        vec!["toast-item:1".to_owned()],
        "归档成功 Toast 出现"
    );
    // 焦点归还「更多操作」触发器：Enter 再开 → Esc 关闭（焦点在 Menu 作用域内 → DismissOverlay(Escape)）。
    run(&mut session, &InputScript::new().key("enter"));
    assert!(
        session.state().menu_open,
        "焦点归还触发器，Enter 重新打开 Menu"
    );
    run(&mut session, &InputScript::new().key("escape"));
    assert!(!session.state().menu_open, "Esc 关闭 Menu");
    assert!(
        session
            .state()
            .log
            .contains(&"menu:dismiss:escape".to_owned()),
        "Menu 关闭原因 Escape：{:?}",
        session.state().log
    );

    // ===== 5) 文件夹切换：点击侧栏「归档」→ 列表 24 封、选中清空、滚动回顶；选择归档第 0 封 =====
    let archive_bounds = bounds_of(by_name(&snapshot_of(&mut session), Role::ListItem, "归档"));
    let (ax, ay) = center(archive_bounds);
    run(&mut session, &InputScript::new().click(ax, ay));
    assert_eq!(session.state().folder, MailFolder::Archive);
    assert_eq!(session.state().selected, None);
    assert!(session.state().log.contains(&"folder:归档".to_owned()));
    let archive_snapshot = snapshot_of(&mut session);
    let archive_list = archive_snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::List)
        .expect("归档文件夹 List 容器");
    assert_eq!(
        archive_list.collection,
        Some(gelv_ui::semantics::Collection::container(24)),
        "切换文件夹后列表逻辑项数 = 24"
    );
    assert!(
        list_items(&archive_snapshot).len() < 24,
        "归档列表同样只实现可见窗口"
    );
    let archive_row0 = mail::mail_record(MailFolder::Archive, 0);
    let archive_row0_bounds = bounds_of(by_name(
        &archive_snapshot,
        Role::ListItem,
        &archive_row0.subject,
    ));
    let (arx, ary) = center(archive_row0_bounds);
    run(&mut session, &InputScript::new().click(arx, ary));
    assert_eq!(session.state().selected, Some(0), "归档第 0 封选中");
    assert_eq!(session.state().unread_count(MailFolder::Archive), 23);
    let final_snapshot = snapshot_of(&mut session);
    assert!(
        final_snapshot.nodes().iter().any(|node| {
            node.role == Role::Text
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains(&archive_row0.subject))
        }),
        "归档文件夹阅读栏显示选中邮件"
    );
    let final_capture = session.capture().expect("最终捕获");
    assert!(
        overlay_rect(&final_capture, "toast-item:1").is_some(),
        "归档成功 Toast 仍在栈中（ManualClock 不推进超时）"
    );
    session
        .advance_clock(Duration::from_millis(20))
        .expect("推进时钟");
    assert_eq!(session.state().selected, Some(0), "时钟推进不改变样例选择");
}
