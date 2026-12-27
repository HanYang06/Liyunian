#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::items_after_statements
)]
//! Toast 宿主模型集成测试（纯 CPU、可控时间推进）：可见上限 3、等待 FIFO 16 与溢出丢弃、模态规则
//! （信息型照常显示/播报/计时；可交互暂缓冻结；等待交互项被跳过不阻塞信息型；暂缓优先恢复且不重播）、
//! 4s/8s 时长、悬停/焦点/窗口失活暂停与剩余继续、减少动态效果不改计时、Closing 不可交互、动作只发一次、
//! 关闭按钮/Esc 为 Dismissed、宿主清理、Announce 一次与 tone→live 映射、next_deadline、重复文案独立。

use std::time::Duration;

use gelv_ui::overlays::{
    TOAST_CLOSE_LABEL, TOAST_MAX_DEFERRED, TOAST_MAX_VISIBLE, TOAST_WAITING_CAPACITY,
    ToastEndReason, ToastHostConfig, ToastHostEvent, ToastHostModel, ToastHostState, ToastId,
    ToastInfo, ToastSpec, ToastStatus, ToastTone,
};

/// 测试消息类型（动作消息）。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    /// 动作携带的语义消息。
    Action(&'static str),
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn id(value: u64) -> ToastId {
    ToastId::new(value)
}

/// 退场时长为 0 的配置（结束即移除、便于精确验证补位与事件序列）。
fn instant_exit() -> ToastHostConfig {
    ToastHostConfig::default().with_exit_duration(Duration::ZERO)
}

/// 新建（投递句柄、宿主模型）对。
fn host_with(config: ToastHostConfig) -> (ToastHostState<Msg>, ToastHostModel<Msg>) {
    let state: ToastHostState<Msg> = ToastHostState::new();
    let model = ToastHostModel::new(state.clone(), config);
    (state, model)
}

fn announce(toast: u64, tone: ToastTone, message: &str) -> ToastHostEvent<Msg> {
    ToastHostEvent::Announce {
        id: id(toast),
        tone,
        live: tone.live(),
        message: message.to_owned(),
    }
}

fn removed(toast: u64, reason: ToastEndReason) -> ToastHostEvent<Msg> {
    ToastHostEvent::Removed {
        id: id(toast),
        reason,
    }
}

fn ids(range: std::ops::RangeInclusive<u64>) -> Vec<ToastId> {
    range.map(ToastId::new).collect()
}

/// 取一条存在 Toast 的快照（不存在则测试失败）。
fn info(host: &ToastHostModel<Msg>, value: u64) -> ToastInfo {
    host.toast(id(value)).expect("Toast 应存在")
}

#[test]
fn visible_capacity_is_three_fourth_waits_and_visible_is_never_preempted() {
    let (state, mut host) = host_with(instant_exit());
    for text in ["一", "二", "三", "四", "五"] {
        state.push(ToastSpec::info(text));
    }
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "一"),
            announce(2, ToastTone::Info, "二"),
            announce(3, ToastTone::Info, "三"),
        ]
    );
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), ids(4..=5));
    let first = host.toast(id(1)).expect("toast 1");
    assert_eq!(first.status, ToastStatus::Visible);
    assert_eq!(first.remaining, secs(4));
    assert!(first.announced);
    assert!(!first.paused);
    let fourth = host.toast(id(4)).expect("toast 4");
    assert_eq!(fourth.status, ToastStatus::Waiting);
    assert!(!fourth.announced);
    assert_eq!(fourth.remaining, secs(4));
    assert_eq!(host.next_deadline(), Some(secs(4)));

    // 高优先级 tone（danger）不抢占可见项：进入等待。
    state.push(ToastSpec::danger("六"));
    let events = host.tick(ms(1000));
    assert!(events.is_empty());
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), ids(4..=6));

    // 1..3 同时超时：按到达顺序 Removed；空出的 3 个名额按等待顺序补入 4、5、6 并各播报一次。
    let events = host.tick(secs(4));
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::Timeout),
            removed(2, ToastEndReason::Timeout),
            removed(3, ToastEndReason::Timeout),
            announce(4, ToastTone::Info, "四"),
            announce(5, ToastTone::Info, "五"),
            announce(6, ToastTone::Danger, "六"),
        ]
    );
    assert_eq!(host.visible_ids(), ids(4..=6));
    assert!(host.waiting_ids().is_empty());
}

#[test]
fn waiting_queue_capacity_sixteen_drops_oldest_waiting_as_host_cleared_without_announce() {
    assert_eq!(TOAST_MAX_VISIBLE, 3);
    assert_eq!(TOAST_WAITING_CAPACITY, 16);
    assert_eq!(TOAST_MAX_DEFERRED, 3);
    assert_eq!(TOAST_CLOSE_LABEL, "关闭通知");

    let (state, mut host) = host_with(instant_exit());
    for index in 1..=20 {
        state.push(ToastSpec::info(format!("m{index}")));
    }
    let events = host.tick(Duration::ZERO);
    // 1..3 进入可见并播报；等待 4..20 共 17 条 → 丢弃最早的等待项 4（不显示、不播报、不触发动作）。
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "m1"),
            announce(2, ToastTone::Info, "m2"),
            announce(3, ToastTone::Info, "m3"),
            removed(4, ToastEndReason::HostCleared),
        ]
    );
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), ids(5..=20));
    assert_eq!(host.toast(id(4)), None);
    assert!(events.iter().all(
        |event| !matches!(event, ToastHostEvent::Announce { message, .. } if message == "m4")
    ));

    // 队列满时后续投递仍丢最早等待项（id 5），可见项不受影响。
    state.push(ToastSpec::info("m21"));
    let events = host.tick(ms(1000));
    assert_eq!(events, vec![removed(5, ToastEndReason::HostCleared)]);
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), ids(6..=21));
    assert_eq!(host.toast(id(5)), None);
    // 被丢弃项从未进入可见堆叠、未被播报。
    assert_eq!(host.toast(id(21)).map(|info| info.announced), Some(false));
}

#[test]
fn modal_rules_skip_interactive_waiting_without_blocking_info_and_deferred_resumes_first() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("动作A").action("执行", Msg::Action("a"))); // id1 带动作 8s
    state.push(ToastSpec::warning("仅关闭").dismissible(true)); // id2 仅关闭 4s
    state.push(ToastSpec::info("信息C")); // id3 信息 4s
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "动作A"),
            announce(2, ToastTone::Warning, "仅关闭"),
            announce(3, ToastTone::Info, "信息C"),
        ]
    );
    let events = host.tick(secs(1));
    assert!(events.is_empty());
    assert_eq!(info(&host, 1).remaining, secs(7));
    assert_eq!(info(&host, 2).remaining, secs(3));
    assert_eq!(info(&host, 3).remaining, secs(3));

    // 模态打开：可见可交互 Toast（1、2）立即退出可见堆叠、冻结剩余时长进入暂缓区；信息型 3 照常显示。
    let events = host.set_modal_open(true);
    assert!(events.is_empty());
    assert!(host.is_modal_open());
    assert_eq!(host.visible_ids(), vec![id(3)]);
    assert_eq!(host.deferred_ids(), vec![id(1), id(2)]);
    assert!(host.waiting_ids().is_empty());
    assert_eq!(info(&host, 1).status, ToastStatus::Deferred);
    assert_eq!(info(&host, 1).remaining, secs(7));
    assert_eq!(info(&host, 2).status, ToastStatus::Deferred);
    assert_eq!(info(&host, 2).remaining, secs(3));
    assert_eq!(info(&host, 3).status, ToastStatus::Visible);

    // 模态期间新投递：可交互 4 被跳过、不阻塞后面的信息型 5、6；信息型照常显示、播报、计时。
    state.push(ToastSpec::info("动作D").action("执行", Msg::Action("d"))); // id4
    state.push(ToastSpec::success("信息E")); // id5
    state.push(ToastSpec::info("信息F")); // id6
    let events = host.tick(secs(2)); // 距上次 tick 1s
    assert_eq!(
        events,
        vec![
            announce(5, ToastTone::Success, "信息E"),
            announce(6, ToastTone::Info, "信息F"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(3), id(5), id(6)]);
    assert_eq!(host.waiting_ids(), vec![id(4)]);
    assert_eq!(host.deferred_ids(), vec![id(1), id(2)]);
    assert_eq!(info(&host, 3).remaining, secs(2)); // 信息型在模态期间照常计时
    assert_eq!(info(&host, 5).remaining, secs(4));
    assert_eq!(info(&host, 1).remaining, secs(7)); // 暂缓冻结不计时
    assert_eq!(info(&host, 2).remaining, secs(3));

    // 模态全关：暂缓项优先，但可见堆叠已满（3、5、6）不抢占 → 暂缓项等待空位；不重播。
    let events = host.set_modal_open(false);
    assert!(events.is_empty());
    assert_eq!(host.deferred_ids(), vec![id(1), id(2)]);
    assert_eq!(host.waiting_ids(), vec![id(4)]);
    assert_eq!(host.visible_ids(), vec![id(3), id(5), id(6)]);

    // 3 超时：空位先给暂缓项 1（不重播），不播报；5、6 不变。
    let events = host.tick(secs(4)); // 距上次 tick 2s
    assert_eq!(events, vec![removed(3, ToastEndReason::Timeout)]);
    assert_eq!(host.visible_ids(), vec![id(1), id(5), id(6)]);
    assert_eq!(host.deferred_ids(), vec![id(2)]);
    assert_eq!(host.waiting_ids(), vec![id(4)]);
    assert_eq!(info(&host, 1).status, ToastStatus::Visible);
    assert_eq!(info(&host, 1).remaining, secs(7)); // 冻结剩余时长
    assert!(info(&host, 1).announced);

    // 结束 5：空位给暂缓项 2（不重播）；4 仍等待（优先暂缓）。
    let events = host.dismiss(id(5));
    assert_eq!(events, vec![removed(5, ToastEndReason::Dismissed)]);
    assert_eq!(host.visible_ids(), vec![id(1), id(2), id(6)]);
    assert!(host.deferred_ids().is_empty());
    assert_eq!(host.waiting_ids(), vec![id(4)]);
    assert!(info(&host, 2).announced);
    assert_eq!(info(&host, 2).remaining, secs(3));

    // 结束 6：暂缓区已空 → 等待队列 4 首次进入可见并播报一次（8s 带动作）。
    let events = host.dismiss(id(6));
    assert_eq!(
        events,
        vec![
            removed(6, ToastEndReason::Dismissed),
            announce(4, ToastTone::Info, "动作D"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(1), id(2), id(4)]);
    assert!(host.waiting_ids().is_empty());
    assert_eq!(info(&host, 4).remaining, secs(8));
    assert!(info(&host, 4).announced);
}

#[test]
fn visible_interactive_toasts_freeze_into_deferred_and_resume_from_frozen_remaining() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("带动作").action("执行", Msg::Action("save"))); // id1 8s
    state.push(ToastSpec::warning("只有关闭").dismissible(true)); // id2 4s
    state.push(ToastSpec::info("纯信息")); // id3 4s
    assert_eq!(host.tick(Duration::ZERO).len(), 3);
    assert!(host.tick(ms(1000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(7000));
    assert_eq!(info(&host, 2).remaining, ms(3000));
    assert_eq!(info(&host, 3).remaining, ms(3000));

    let events = host.set_modal_open(true);
    assert!(events.is_empty());
    assert_eq!(host.visible_ids(), vec![id(3)]);
    assert_eq!(host.deferred_ids(), vec![id(1), id(2)]);
    assert_eq!(info(&host, 1).status, ToastStatus::Deferred);
    assert_eq!(info(&host, 1).remaining, ms(7000));
    assert_eq!(info(&host, 2).remaining, ms(3000));
    assert!(
        !info(&host, 1).paused,
        "暂缓不是暂停（仅 Visible 可能 paused）"
    );

    // 模态期间信息型继续计时并超时；暂缓项冻结不动。
    let events = host.tick(ms(5000)); // 距上次 tick 4s → id3 3s 超时
    assert_eq!(events, vec![removed(3, ToastEndReason::Timeout)]);
    assert_eq!(host.deferred_ids(), vec![id(1), id(2)]);
    assert_eq!(info(&host, 1).remaining, ms(7000));
    assert_eq!(info(&host, 2).remaining, ms(3000));
    assert!(host.visible_ids().is_empty());

    // 模态全关：暂缓项优先立即恢复（无 Announce、无 Removed），从冻结剩余时长继续。
    let events = host.set_modal_open(false);
    assert!(events.is_empty());
    assert_eq!(host.visible_ids(), vec![id(1), id(2)]);
    assert!(host.deferred_ids().is_empty());
    assert_eq!(info(&host, 1).remaining, ms(7000));
    assert_eq!(info(&host, 2).remaining, ms(3000));
    assert!(info(&host, 1).announced && info(&host, 2).announced);

    let events = host.tick(ms(7000)); // 距上次 tick 2s
    assert!(events.is_empty());
    assert_eq!(info(&host, 1).remaining, ms(5000));
    assert_eq!(info(&host, 2).remaining, ms(1000));
    let events = host.tick(ms(8000)); // 距上次 tick 1s → id2 超时
    assert_eq!(events, vec![removed(2, ToastEndReason::Timeout)]);
    assert_eq!(info(&host, 1).remaining, ms(4000));
    assert_eq!(host.visible_ids(), vec![id(1)]);
    let events = host.tick(ms(12_000)); // 距上次 tick 4s → id1 超时
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);
    assert!(host.visible_ids().is_empty());
}

#[test]
fn default_durations_are_four_seconds_and_action_eight_seconds() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("信息")); // 1 → 4s
    state.push(ToastSpec::info("可关闭").dismissible(true)); // 2 → 只有关闭按钮不延长（4s）
    state.push(ToastSpec::info("带动作").action("做", Msg::Action("do"))); // 3 → 8s
    assert_eq!(host.tick(Duration::ZERO).len(), 3);
    assert_eq!(info(&host, 1).remaining, secs(4));
    assert_eq!(info(&host, 2).remaining, secs(4));
    assert_eq!(info(&host, 3).remaining, secs(8));
    assert_eq!(host.next_deadline(), Some(secs(4)));

    assert!(host.tick(ms(3999)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(1));
    let events = host.tick(ms(4000));
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::Timeout),
            removed(2, ToastEndReason::Timeout),
        ]
    );
    assert_eq!(info(&host, 3).remaining, secs(4));
    assert_eq!(host.visible_ids(), vec![id(3)]);
    assert_eq!(host.next_deadline(), Some(ms(8000)));

    assert!(host.tick(ms(7999)).is_empty());
    let events = host.tick(ms(8000));
    assert_eq!(events, vec![removed(3, ToastEndReason::Timeout)]);
    assert!(host.visible_ids().is_empty());
    assert_eq!(host.next_deadline(), None);
}

#[test]
fn pause_by_hover_focus_and_window_inactive_resumes_from_remaining() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("计时"));
    let events = host.tick(Duration::ZERO);
    assert_eq!(events, vec![announce(1, ToastTone::Info, "计时")]);
    assert_eq!(host.next_deadline(), Some(secs(4)));
    assert!(host.tick(ms(1500)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(2500));
    assert_eq!(host.next_deadline(), Some(secs(4)));

    // 悬停暂停：不产生截止时刻、不播报。
    assert!(host.set_hovered(id(1), true));
    assert!(info(&host, 1).paused);
    assert!(host.is_paused(id(1)));
    assert_eq!(host.next_deadline(), None);
    assert!(host.tick(ms(3000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(2500));

    // 焦点也暂停；先解除悬停仍因焦点暂停。
    assert!(host.set_focused(id(1), true));
    assert!(host.set_hovered(id(1), false));
    assert!(info(&host, 1).paused);
    assert!(host.tick(ms(10_000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(2500));

    // 窗口失活也暂停；解除焦点仍因窗口失活暂停。
    host.set_window_active(false);
    assert!(host.set_focused(id(1), false));
    assert!(info(&host, 1).paused);
    assert!(host.tick(ms(12_000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(2500));

    // 全部解除：从剩余 2500ms 继续（last_now=12000 → 截止 14500），不重新计时。
    host.set_window_active(true);
    assert!(!info(&host, 1).paused);
    assert_eq!(host.next_deadline(), Some(ms(14_500)));
    assert!(host.tick(ms(13_500)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(1000));
    assert!(host.tick(ms(14_499)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(1));
    let events = host.tick(ms(14_500));
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);
    assert_eq!(host.toast(id(1)), None);
    assert_eq!(host.next_deadline(), None);

    // 非可见/不存在条目的悬停/焦点设置不生效。
    assert!(!host.set_hovered(id(1), true));
    assert!(!host.set_focused(id(1), true));
    assert!(!host.set_hovered(id(99), true));
    assert!(!host.set_focused(id(99), false));

    // 焦点停在 Toast 内可无限暂停（大时长推进不减、不超时）。
    state.push(ToastSpec::info("聚焦暂停"));
    assert_eq!(host.tick(ms(20_000)).len(), 1);
    assert!(host.set_focused(id(2), true));
    let events = host.tick(Duration::from_secs(100_000));
    assert!(events.is_empty());
    assert_eq!(info(&host, 2).remaining, secs(4));
    assert_eq!(host.next_deadline(), None);
    // 离开焦点后恢复并正常超时。
    assert!(host.set_focused(id(2), false));
    let events = host.tick(Duration::from_secs(104_000)); // 距 120000 4s
    assert_eq!(events, vec![removed(2, ToastEndReason::Timeout)]);
}

#[test]
fn modal_keeps_info_timing_and_reduced_motion_changes_only_exit_immediacy() {
    // 模态期间信息型照常计时与超时（不被模态暂停）。
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("信息"));
    assert_eq!(
        host.tick(Duration::ZERO),
        vec![announce(1, ToastTone::Info, "信息")]
    );
    assert!(host.set_modal_open(true).is_empty());
    assert_eq!(host.visible_ids(), vec![id(1)]);
    assert_eq!(info(&host, 1).status, ToastStatus::Visible);
    assert!(!info(&host, 1).paused);
    assert!(host.tick(ms(1000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(3000));
    let events = host.tick(ms(4000));
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);

    // 正常动态效果：退场 90ms（motion.duration.fast）后才从宿主移除；结束立即进入 Closing 并腾出可见名额。
    assert_eq!(ToastHostConfig::default().exit_duration(), ms(90));
    assert_eq!(ToastHostConfig::default().effective_exit(), ms(90));
    assert_eq!(ToastHostConfig::default().default_timeout(), secs(4));
    assert_eq!(ToastHostConfig::default().action_timeout(), secs(8));
    let (state, mut host) = host_with(ToastHostConfig::default());
    state.push(ToastSpec::info("退场"));
    assert_eq!(
        host.tick(Duration::ZERO),
        vec![announce(1, ToastTone::Info, "退场")]
    );
    assert!(host.tick(ms(1000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(3000));
    let events = host.tick(ms(4000));
    assert!(
        events.is_empty(),
        "超时只进入 Closing，退场未结束不 Removed"
    );
    assert_eq!(host.closing_ids(), vec![id(1)]);
    assert_eq!(info(&host, 1).status, ToastStatus::Closing);
    assert_eq!(info(&host, 1).remaining, Duration::ZERO);
    assert!(host.visible_ids().is_empty());
    assert_eq!(host.next_deadline(), Some(ms(4090)));
    assert!(host.tick(ms(4040)).is_empty());
    let events = host.tick(ms(4090));
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);
    assert!(host.closing_ids().is_empty());
    assert_eq!(host.next_deadline(), None);

    // 减少动态效果：计时与暂停规则不变，退场时长为 0（同一 tick 立即移除、立即不可交互）。
    let (state, mut host) = host_with(ToastHostConfig::default().with_reduced_motion(true));
    let config = host.config();
    assert!(config.is_reduced_motion());
    assert_eq!(config.effective_exit(), Duration::ZERO);
    assert_eq!(config.default_timeout(), secs(4));
    assert_eq!(config.action_timeout(), secs(8));
    state.push(ToastSpec::info("减少动态"));
    assert_eq!(
        host.tick(Duration::ZERO),
        vec![announce(1, ToastTone::Info, "减少动态")]
    );
    assert!(host.tick(ms(1000)).is_empty());
    assert_eq!(info(&host, 1).remaining, ms(3000));
    assert!(host.tick(ms(3999)).is_empty());
    let events = host.tick(ms(4000));
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);
    assert_eq!(host.toast(id(1)), None);
    assert!(host.closing_ids().is_empty());
    // 暂停在减少动态效果下仍生效。
    state.push(ToastSpec::info("暂停仍生效"));
    assert_eq!(host.tick(ms(4100)).len(), 1);
    assert!(host.set_hovered(id(2), true));
    assert!(host.tick(ms(5100)).is_empty());
    assert_eq!(info(&host, 2).remaining, ms(4000));
}

#[test]
fn closing_blocks_interactions_and_action_triggers_exactly_once() {
    let (state, mut host) = host_with(ToastHostConfig::default());
    state.push(ToastSpec::info("带动作").action("保存", Msg::Action("save"))); // 1 → 8s
    state.push(ToastSpec::info("普通")); // 2 → 4s
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "带动作"),
            announce(2, ToastTone::Info, "普通"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(1), id(2)]);

    // 动作激活：只发一次 Action 事件；按 ActionTriggered 结束（退场 90ms 后才 Removed）。
    let events = host.activate_action(id(1));
    assert_eq!(
        events,
        vec![ToastHostEvent::Action {
            id: id(1),
            message: Msg::Action("save"),
        }]
    );
    assert_eq!(info(&host, 1).status, ToastStatus::Closing);
    assert_eq!(host.closing_ids(), vec![id(1)]);
    assert_eq!(host.visible_ids(), vec![id(2)]);
    assert!(!info(&host, 1).paused);

    // Closing 条目不再接受动作/关闭/悬停/焦点（不产生二次事件）。
    assert!(host.activate_action(id(1)).is_empty());
    assert!(host.dismiss(id(1)).is_empty());
    assert!(!host.set_hovered(id(1), true));
    assert!(!host.set_focused(id(1), true));
    assert_eq!(info(&host, 1).remaining, Duration::ZERO);

    // 没有动作的 Toast 激活动作：无事件、不结束。
    assert!(host.activate_action(id(2)).is_empty());
    assert_eq!(info(&host, 2).status, ToastStatus::Visible);

    let events = host.tick(ms(40));
    assert!(events.is_empty());
    assert_eq!(info(&host, 2).remaining, ms(3960));
    let events = host.tick(ms(90));
    // 动作触发的移除只带 ActionTriggered，不再另发用户关闭事件。
    assert_eq!(events, vec![removed(1, ToastEndReason::ActionTriggered)]);
    assert_eq!(host.toast(id(1)), None);
    assert_eq!(info(&host, 2).remaining, ms(3910));

    // 关闭按钮（用户关闭）：Dismissed，不触发动作。
    let events = host.dismiss(id(2));
    assert!(events.is_empty(), "退场未结束前只有 Closing");
    assert_eq!(info(&host, 2).status, ToastStatus::Closing);
    assert_eq!(host.closing_ids(), vec![id(2)]);
    let events = host.tick(ms(180));
    assert_eq!(events, vec![removed(2, ToastEndReason::Dismissed)]);
    assert_eq!(host.toast(id(2)), None);
    assert_eq!(host.next_deadline(), None);
    assert!(host.activate_action(id(2)).is_empty());
    assert!(host.dismiss(id(2)).is_empty());
}

#[test]
fn dismiss_only_affects_visible_toasts_and_never_triggers_action() {
    let (state, mut host) = host_with(instant_exit());
    for index in 1..=4 {
        state.push(ToastSpec::info(format!("t{index}")).action("做", Msg::Action("x")));
    }
    assert_eq!(host.tick(Duration::ZERO).len(), 3);
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), vec![id(4)]);

    // 等待项不可关闭（Esc/关闭按钮只对可见项生效）。
    assert!(host.dismiss(id(4)).is_empty());
    assert_eq!(info(&host, 4).status, ToastStatus::Waiting);

    // Esc（运行时映射为 dismiss）只关这一条：Dismissed、不触发动作；腾出名额立即补位并播报。
    let events = host.dismiss(id(1));
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::Dismissed),
            announce(4, ToastTone::Info, "t4"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(2), id(3), id(4)]);
    assert!(host.waiting_ids().is_empty());
    assert!(
        events
            .iter()
            .all(|event| !matches!(event, ToastHostEvent::Action { .. }))
    );
    assert!(host.dismiss(id(99)).is_empty());
    assert!(host.dismiss(id(1)).is_empty());
    // 未被关闭的其他可见项仍带动作、可激活。
    assert_eq!(
        host.activate_action(id(2)),
        vec![
            ToastHostEvent::Action {
                id: id(2),
                message: Msg::Action("x"),
            },
            removed(2, ToastEndReason::ActionTriggered),
        ]
    );
}

#[test]
fn host_clear_removes_everything_with_original_or_host_cleared_reason_without_announce() {
    let (state, mut host) = host_with(ToastHostConfig::default());
    state.push(ToastSpec::info("一")); // 1
    state.push(ToastSpec::info("二").action("做", Msg::Action("a"))); // 2
    state.push(ToastSpec::info("三")); // 3
    state.push(ToastSpec::info("四")); // 4 等待
    state.push(ToastSpec::info("五").dismissible(true)); // 5 等待
    assert_eq!(host.tick(Duration::ZERO).len(), 3);
    assert_eq!(host.visible_ids(), ids(1..=3));
    assert_eq!(host.waiting_ids(), ids(4..=5));

    // 先让一条进入 Closing（Dismissed，退场 90ms 未结束）；结束立即腾出可见名额 → 5 号之前等待的 4 号补入并播报。
    let events = host.dismiss(id(1));
    assert_eq!(events, vec![announce(4, ToastTone::Info, "四")]);
    assert_eq!(host.closing_ids(), vec![id(1)]);
    assert_eq!(host.visible_ids(), vec![id(2), id(3), id(4)]);
    assert_eq!(host.waiting_ids(), vec![id(5)]);

    // 宿主清理：移除全部；已 Closing 的按原原因，其余按 HostCleared；不播报、不触发动作。
    state.clear();
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::Dismissed),
            removed(2, ToastEndReason::HostCleared),
            removed(3, ToastEndReason::HostCleared),
            removed(4, ToastEndReason::HostCleared),
            removed(5, ToastEndReason::HostCleared),
        ]
    );
    assert!(host.visible_ids().is_empty());
    assert!(host.waiting_ids().is_empty());
    assert!(host.deferred_ids().is_empty());
    assert!(host.closing_ids().is_empty());
    assert_eq!(host.next_deadline(), None);
    for index in 1..=5 {
        assert_eq!(host.toast(id(index)), None);
    }
    assert!(events.iter().all(|event| !matches!(
        event,
        ToastHostEvent::Announce { .. } | ToastHostEvent::Action { .. }
    )));

    // 清理之后的新投递正常处理；同一批操作按调用顺序：先投递 6 → 清理 → 再投递 7。
    state.push(ToastSpec::info("六"));
    state.clear();
    state.push(ToastSpec::info("七"));
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            removed(6, ToastEndReason::HostCleared),
            announce(7, ToastTone::Info, "七"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(7)]);
}

#[test]
fn host_clear_also_removes_deferred_toasts() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("带动作").action("做", Msg::Action("a"))); // 1
    state.push(ToastSpec::info("信息")); // 2
    assert_eq!(host.tick(Duration::ZERO).len(), 2);
    assert!(host.set_modal_open(true).is_empty());
    assert_eq!(host.deferred_ids(), vec![id(1)]);
    assert_eq!(host.visible_ids(), vec![id(2)]);
    state.clear();
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::HostCleared),
            removed(2, ToastEndReason::HostCleared),
        ]
    );
    assert!(host.deferred_ids().is_empty());
    assert!(host.visible_ids().is_empty());
    assert_eq!(host.next_deadline(), None);
}

#[test]
fn announce_once_per_toast_with_tone_live_mapping() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("信息")); // 1 polite
    state.push(ToastSpec::success("成功")); // 2 polite
    state.push(ToastSpec::warning("警告")); // 3 polite
    state.push(ToastSpec::danger("危险")); // 4 assertive（等待）
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "信息"),
            announce(2, ToastTone::Success, "成功"),
            announce(3, ToastTone::Warning, "警告"),
        ]
    );
    assert_eq!(host.waiting_ids(), vec![id(4)]);
    assert_eq!(host.toast(id(4)).map(|info| info.announced), Some(false));

    // 第 4 条等待期间从未播报；首次进入可见堆叠 → assertive 播报一次。
    let events = host.dismiss(id(1));
    assert_eq!(
        events,
        vec![
            removed(1, ToastEndReason::Dismissed),
            announce(4, ToastTone::Danger, "危险"),
        ]
    );
    assert!(events.iter().any(|event| matches!(
        event,
        ToastHostEvent::Announce {
            tone: ToastTone::Danger,
            live: gelv_ui::semantics::Live::Assertive,
            message,
            ..
        } if message == "危险"
    )));

    // 悬停/聚焦/暂停/恢复/移除都不再播报（只有 Removed）。
    assert!(host.set_hovered(id(4), true));
    assert!(host.set_focused(id(4), true));
    assert!(host.tick(ms(1000)).is_empty());
    assert!(host.set_focused(id(4), false));
    assert!(host.set_hovered(id(4), false));
    assert!(host.tick(ms(2000)).is_empty());
    let events = host.dismiss(id(4));
    assert_eq!(events, vec![removed(4, ToastEndReason::Dismissed)]);
    assert!(
        events
            .iter()
            .all(|event| matches!(event, ToastHostEvent::Removed { .. }))
    );
}

#[test]
fn duplicate_texts_are_independent_toasts_with_monotonic_ids() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("保存失败"));
    state.push(ToastSpec::info("保存失败"));
    let events = host.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![
            announce(1, ToastTone::Info, "保存失败"),
            announce(2, ToastTone::Info, "保存失败"),
        ]
    );
    let first = host.toast(id(1)).expect("toast 1");
    let second = host.toast(id(2)).expect("toast 2");
    assert_eq!(first.message, second.message);
    assert_ne!(first.id, second.id);

    // 移除其中一条不影响另一条。
    let events = host.dismiss(id(1));
    assert_eq!(events, vec![removed(1, ToastEndReason::Dismissed)]);
    assert_eq!(host.visible_ids(), vec![id(2)]);
    assert_eq!(
        host.toast(id(2)).map(|info| info.status),
        Some(ToastStatus::Visible)
    );

    // 后续 id 继续递增（即使前一条已移除）。
    state.push(ToastSpec::info("第三条"));
    let events = host.tick(Duration::ZERO);
    assert_eq!(events, vec![announce(3, ToastTone::Info, "第三条")]);
    assert_eq!(host.visible_ids(), vec![id(2), id(3)]);

    // 相同文案的动作 Toast 也是独立条目：各自触发一次动作、各自结束。
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("重新加载").action("重试", Msg::Action("retry")));
    state.push(ToastSpec::info("重新加载").action("重试", Msg::Action("retry")));
    assert_eq!(host.tick(Duration::ZERO).len(), 2);
    let first = host.activate_action(id(1));
    assert_eq!(
        first,
        vec![
            ToastHostEvent::Action {
                id: id(1),
                message: Msg::Action("retry"),
            },
            removed(1, ToastEndReason::ActionTriggered),
        ]
    );
    assert_eq!(
        host.toast(id(2)).map(|info| info.status),
        Some(ToastStatus::Visible)
    );
    let second = host.activate_action(id(2));
    assert_eq!(
        second,
        vec![
            ToastHostEvent::Action {
                id: id(2),
                message: Msg::Action("retry"),
            },
            removed(2, ToastEndReason::ActionTriggered),
        ]
    );
}

#[test]
fn modal_open_with_interactive_waiting_keeps_relative_order_and_fills_info_first() {
    let (state, mut host) = host_with(instant_exit());
    assert!(host.set_modal_open(true).is_empty());
    assert!(host.is_modal_open());
    state.push(ToastSpec::info("动作A").action("做", Msg::Action("a"))); // 1 交互
    state.push(ToastSpec::info("信息B")); // 2 信息
    state.push(ToastSpec::info("动作C").dismissible(true)); // 3 交互
    state.push(ToastSpec::success("信息D")); // 4 信息
    let events = host.tick(Duration::ZERO);
    // 交互式等待项被跳过且不阻塞后面的信息型；信息型进入可见并播报。
    assert_eq!(
        events,
        vec![
            announce(2, ToastTone::Info, "信息B"),
            announce(4, ToastTone::Success, "信息D"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(2), id(4)]);
    assert_eq!(host.waiting_ids(), vec![id(1), id(3)]); // 保持相对顺序
    assert!(!host.toast(id(1)).expect("1").announced);
    assert!(!host.toast(id(3)).expect("3").announced);

    // 模态关闭：交互式等待项按到达顺序补入剩余 1 个空位（先 1；3 仍等待）。
    let events = host.set_modal_open(false);
    assert_eq!(events, vec![announce(1, ToastTone::Info, "动作A")]);
    assert_eq!(host.visible_ids(), vec![id(1), id(2), id(4)]);
    assert_eq!(host.waiting_ids(), vec![id(3)]);
    // 再结束一条 → 3 首次可见并播报一次。
    let events = host.dismiss(id(2));
    assert_eq!(
        events,
        vec![
            removed(2, ToastEndReason::Dismissed),
            announce(3, ToastTone::Info, "动作C"),
        ]
    );
    assert_eq!(host.visible_ids(), vec![id(1), id(3), id(4)]);
}

#[test]
fn next_deadline_covers_timeouts_exit_and_pending_inbox() {
    let (state, mut host) = host_with(ToastHostConfig::default());
    assert_eq!(host.next_deadline(), None);
    state.push(ToastSpec::info("计时"));
    // 有待处理的投递 → 需要用当前时刻立即 tick。
    assert_eq!(host.next_deadline(), Some(Duration::ZERO));
    assert_eq!(
        host.tick(Duration::ZERO),
        vec![announce(1, ToastTone::Info, "计时")]
    );
    assert_eq!(host.next_deadline(), Some(ms(4000)));
    assert!(host.tick(ms(1000)).is_empty());
    assert_eq!(host.next_deadline(), Some(ms(4000)));

    // 暂停不产生截止时刻；解除后恢复为剩余时长对应的时刻。
    assert!(host.set_hovered(id(1), true));
    assert_eq!(host.next_deadline(), None);
    assert!(host.set_hovered(id(1), false));
    assert_eq!(host.next_deadline(), Some(ms(4000)));
    host.set_window_active(false);
    assert_eq!(host.next_deadline(), None);
    host.set_window_active(true);
    assert_eq!(host.next_deadline(), Some(ms(4000)));

    // 超时进入 Closing（90ms 退场）→ 截止时刻为退场终点。
    let events = host.tick(ms(4000));
    assert!(events.is_empty());
    assert_eq!(
        host.toast(id(1)).map(|info| info.status),
        Some(ToastStatus::Closing)
    );
    assert_eq!(host.next_deadline(), Some(ms(4090)));

    // 退场期间有新投递 → 立即 tick（last_now=4000）推进补位/播报；Closing 仍按自己的截止时刻移除。
    state.push(ToastSpec::info("新消息"));
    assert_eq!(host.next_deadline(), Some(ms(4000)));
    let events = host.tick(ms(4000));
    assert_eq!(events, vec![announce(2, ToastTone::Info, "新消息")]);
    assert_eq!(host.next_deadline(), Some(ms(4090)));
    let events = host.tick(ms(4090));
    assert_eq!(events, vec![removed(1, ToastEndReason::Timeout)]);
    assert_eq!(info(&host, 2).remaining, ms(3910));
    assert_eq!(host.next_deadline(), Some(ms(8000)));

    // 等待/暂缓项不产生截止时刻。
    let (state, mut host) = host_with(instant_exit());
    for index in 1..=4 {
        state.push(ToastSpec::info(format!("w{index}")));
    }
    assert_eq!(host.tick(Duration::ZERO).len(), 3);
    assert_eq!(host.next_deadline(), Some(ms(4000))); // 只看可见项
    // 模态打开：可交互等待项/暂缓项不产生截止时刻；若没有可见信息型 → None。
    let (state, mut host) = host_with(instant_exit());
    assert!(host.set_modal_open(true).is_empty());
    state.push(ToastSpec::info("交互").action("做", Msg::Action("a")));
    assert!(host.tick(Duration::ZERO).is_empty());
    assert_eq!(host.next_deadline(), None);
    assert_eq!(host.waiting_ids().len(), 1);
}

#[test]
fn set_modal_open_is_idempotent_and_returns_no_events_when_unchanged() {
    let (state, mut host) = host_with(instant_exit());
    state.push(ToastSpec::info("信息"));
    assert_eq!(host.tick(Duration::ZERO).len(), 1);
    assert!(!host.is_modal_open());
    assert!(host.set_modal_open(false).is_empty());
    assert!(!host.is_modal_open());
    // 信息型不受模态影响：可见、不播报、不计暂停。
    assert!(host.set_modal_open(true).is_empty());
    assert_eq!(host.visible_ids(), vec![id(1)]);
    assert!(!host.toast(id(1)).expect("info").paused);
    assert!(host.set_modal_open(true).is_empty());
    assert_eq!(host.visible_ids(), vec![id(1)]);
    // 状态查询名与 Display 稳定。
    assert_eq!(ToastStatus::Waiting.as_str(), "waiting");
    assert_eq!(ToastStatus::Deferred.to_string(), "deferred");
    assert_eq!(ToastStatus::Visible.as_str(), "visible");
    assert_eq!(ToastStatus::Closing.as_str(), "closing");
    // 投递句柄克隆共享同一窗口队列。
    let handle = state.clone();
    handle.push(ToastSpec::info("共享句柄"));
    let events = host.tick(Duration::ZERO);
    assert_eq!(events.len(), 1);
    assert_eq!(host.visible_ids(), vec![id(1), id(2)]);
}
