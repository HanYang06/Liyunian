#![allow(clippy::doc_markdown, clippy::similar_names, clippy::too_many_lines)]
//! 布局原语的公开调用面测试（纯 CPU，不打开窗口、不依赖 test-support）：
//! 根导出与构造器形状、From/Into<Element<M>>、静态诊断原文与深度优先顺序、共享闭集与 SplitState 公开值。
//! 几何算法与 crate 内 lowering/Split 纯模型由 src/layout.rs 的单元测试覆盖。

use std::rc::Rc;

use gelv_ui::box_model::FillWeight;
use gelv_ui::{
    AccessibleName, Adaptive, Box, CrossAxis, Element, Grid, GridTrack, HStack, MainAxis,
    SizeClass, SizeRule, Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, UiError,
    VStack, tokens,
};

/// 页面消息：Clone 但非 Send/Sync（带 Rc），证明布局元素只要求 M: Clone + 'static。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Resize,
    Reset,
    Payload(Rc<String>),
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "期望 {expected}，实际 {actual}"
    );
}

#[test]
fn layout_builders_use_public_token_and_closed_set_api_and_convert_to_elements() {
    let _non_send = Msg::Payload(Rc::new(String::from("消息")));
    let hstack: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .justify(MainAxis::SpaceBetween)
        .align(CrossAxis::Baseline)
        .width(SizeRule::hug())
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Box::new())
        .child(Spacer::new())
        .children([Box::new(), Box::new()])
        .into();
    assert!(hstack.validate().is_ok());

    let vstack: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_2)
        .justify(MainAxis::Center)
        .align(CrossAxis::End)
        .width(SizeRule::fill(FillWeight::TWO))
        .height(SizeRule::hug())
        .child(Box::new())
        .children(vec![Element::<Msg>::from(Box::new())])
        .into();
    assert!(vstack.validate().is_ok());
    let empty_hstack: Element<()> = HStack::new().into();
    assert!(empty_hstack.validate().is_ok());
    let empty_vstack: Element<()> = VStack::new().into();
    assert!(empty_vstack.validate().is_ok());
    let _default_hstack: HStack<()> = HStack::default();
    let _default_vstack: VStack<()> = VStack::default();

    // GridTrack 的三个 const 构造器；fraction(0) 归一为 1。
    assert_eq!(
        GridTrack::fixed(tokens::SPACE_4),
        GridTrack::Fixed(tokens::SPACE_4)
    );
    assert_eq!(GridTrack::fraction(0), GridTrack::fraction(1));
    assert_eq!(GridTrack::fraction(3), GridTrack::Fraction(3));
    assert_eq!(GridTrack::auto(), GridTrack::Auto);

    let grid: Element<Msg> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::auto(),
            GridTrack::fraction(2),
        ])
        .column_gap(tokens::SPACE_2)
        .row_gap(tokens::SPACE_1)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::hug())
        .child(Box::new())
        .children([Box::new(), Box::new()])
        .into();
    assert!(grid.validate().is_ok());

    // Adaptive：任意设置顺序都合法，默认 Fill(1)/Fill(1)。
    let adaptive: Element<Msg> = Adaptive::new()
        .expanded(Box::new())
        .compact(Box::new())
        .medium(Box::new())
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into();
    assert!(adaptive.validate().is_ok());
    let _default_adaptive: Adaptive<()> = Adaptive::default();

    // Spacer 非泛型，对任意消息类型 Into<Element<M>>。
    let spacer_msg: Element<Msg> = Spacer::new().into();
    let spacer_unit: Element<()> = Spacer::new().into();
    let spacer_byte: Element<u8> = Spacer::new().into();
    assert!(spacer_msg.validate().is_ok());
    assert!(spacer_unit.validate().is_ok());
    assert!(spacer_byte.validate().is_ok());

    // SplitPane：全部公开调项 + 自定义分隔条名称；From/Into 转换。
    let state = SplitState::new(SplitRatio::percent(30));
    let split: Element<Msg> = SplitPane::new(SplitDirection::Horizontal, state)
        .first(Box::new())
        .second(Box::new())
        .min_first(tokens::SPACE_6)
        .min_second(tokens::SPACE_5)
        .draggable(true)
        .divider_name("调整侧栏宽度")
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .on_resize(Msg::Resize)
        .on_reset(Msg::Reset)
        .into();
    assert!(split.validate().is_ok());
    let split_name: AccessibleName = AccessibleName::new("侧栏宽度").expect("非空名称");
    let split2: Element<()> =
        SplitPane::new(SplitDirection::Vertical, SplitState::new(SplitRatio::HALF))
            .second(Box::new())
            .first(Box::new())
            .divider_name(split_name)
            .into();
    assert!(split2.validate().is_ok());

    // 闭集枚举均可构造/读取；SizeClass 是公开共享类型。
    for class in [SizeClass::Compact, SizeClass::Medium, SizeClass::Expanded] {
        assert!(matches!(
            class,
            SizeClass::Compact | SizeClass::Medium | SizeClass::Expanded
        ));
    }
    for axis in [
        MainAxis::Start,
        MainAxis::Center,
        MainAxis::End,
        MainAxis::SpaceBetween,
    ] {
        let _ = axis;
    }
    for axis in [
        CrossAxis::Start,
        CrossAxis::Center,
        CrossAxis::End,
        CrossAxis::Baseline,
    ] {
        let _ = axis;
    }
    for direction in [SplitDirection::Horizontal, SplitDirection::Vertical] {
        let _ = direction;
    }
}

#[test]
fn layout_static_diagnostics_use_contract_text() {
    // VStack + Baseline。
    let vstack: Element<()> = VStack::new().align(CrossAxis::Baseline).into();
    let error: UiError = vstack.validate().expect_err("VStack Baseline 必须失败");
    assert_eq!(error.message(), "VStack 不支持基线对齐（只有 HStack 支持）");
    let hstack_baseline: Element<()> = HStack::new().align(CrossAxis::Baseline).into();
    assert!(hstack_baseline.validate().is_ok(), "HStack Baseline 合法");

    // Grid 缺列 / 空列。
    let missing: Element<()> = Grid::new().into();
    assert_eq!(
        missing.validate().expect_err("缺列").message(),
        "Grid 缺少列轨道"
    );
    let empty: Element<()> = Grid::new().columns(Vec::<GridTrack>::new()).into();
    assert_eq!(
        empty.validate().expect_err("空列").message(),
        "Grid 缺少列轨道"
    );
    let with_column: Element<()> = Grid::new().columns([GridTrack::fraction(1)]).into();
    assert!(with_column.validate().is_ok());

    // Adaptive 缺方案：按 Compact → Medium → Expanded 报第一条。
    let none: Element<()> = Adaptive::new().into();
    assert_eq!(
        none.validate().expect_err("缺方案").message(),
        "Adaptive 缺少 Compact 方案"
    );
    let only_compact: Element<()> = Adaptive::new().compact(Box::new()).into();
    assert_eq!(
        only_compact.validate().expect_err("缺方案").message(),
        "Adaptive 缺少 Medium 方案"
    );
    let compact_medium: Element<()> = Adaptive::new()
        .compact(Box::new())
        .medium(Box::new())
        .into();
    assert_eq!(
        compact_medium.validate().expect_err("缺方案").message(),
        "Adaptive 缺少 Expanded 方案"
    );
    let all: Element<()> = Adaptive::new()
        .compact(Box::new())
        .medium(Box::new())
        .expanded(Box::new())
        .into();
    assert!(all.validate().is_ok());

    // SplitPane 缺第一/第二窗格。
    let neither: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .into();
    assert_eq!(
        neither.validate().expect_err("缺第一窗格").message(),
        "SplitPane 缺少第一窗格"
    );
    let second_only: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .second(Box::new())
    .into();
    assert_eq!(
        second_only.validate().expect_err("缺第一窗格").message(),
        "SplitPane 缺少第一窗格"
    );
    let first_only: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(Box::new())
    .into();
    assert_eq!(
        first_only.validate().expect_err("缺第二窗格").message(),
        "SplitPane 缺少第二窗格"
    );
    let both: Element<()> =
        SplitPane::new(SplitDirection::Vertical, SplitState::new(SplitRatio::HALF))
            .first(Box::new())
            .second(Box::new())
            .into();
    assert!(both.validate().is_ok());
}

#[test]
fn layout_validation_is_depth_first_and_checks_node_diagnostic_before_children() {
    // HStack 自身无诊断 → 子元素的诊断按声明顺序深度优先返回。
    let nested: Element<()> = HStack::new()
        .child(Box::new())
        .child(Element::<()>::diagnostic("子诊断"))
        .child(Element::<()>::diagnostic("第二个诊断"))
        .into();
    assert_eq!(nested.validate().expect_err("子诊断").message(), "子诊断");

    // 嵌套布局节点继承深度优先：VStack 的静态诊断先于其子诊断。
    let nested_vstack: Element<()> = VStack::new()
        .align(CrossAxis::Baseline)
        .child(Element::<()>::diagnostic("子诊断"))
        .into();
    let outer: Element<()> = HStack::new().child(Box::new()).child(nested_vstack).into();
    assert_eq!(
        outer.validate().expect_err("子 VStack 诊断").message(),
        "VStack 不支持基线对齐（只有 HStack 支持）"
    );

    // 节点自身诊断先于子元素：Grid 缺列 + 子诊断 → Grid 缺列。
    let grid: Element<()> = Grid::new()
        .child(Element::<()>::diagnostic("子诊断"))
        .into();
    assert_eq!(
        grid.validate().expect_err("Grid").message(),
        "Grid 缺少列轨道"
    );

    // Adaptive 缺方案诊断先于已有方案里的子诊断；全部方案都存在时按 Compact→Medium→Expanded 深度优先。
    let adaptive_missing: Element<()> = Adaptive::new()
        .compact(Element::<()>::diagnostic("Compact 方案诊断"))
        .into();
    assert_eq!(
        adaptive_missing.validate().expect_err("Adaptive").message(),
        "Adaptive 缺少 Medium 方案"
    );
    let adaptive_children: Element<()> = Adaptive::new()
        .compact(Element::<()>::diagnostic("Compact 方案诊断"))
        .medium(Box::new())
        .expanded(Element::<()>::diagnostic("Expanded 方案诊断"))
        .into();
    assert_eq!(
        adaptive_children
            .validate()
            .expect_err("Adaptive 子诊断")
            .message(),
        "Compact 方案诊断"
    );

    // SplitPane 缺第二窗格诊断先于第一窗格里的子诊断。
    let split_missing: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(Element::<()>::diagnostic("第一窗格诊断"))
    .into();
    assert_eq!(
        split_missing.validate().expect_err("SplitPane").message(),
        "SplitPane 缺少第二窗格"
    );
}

#[test]
fn split_ratio_and_state_public_values_are_clamped_and_shared() {
    assert_eq!(SplitRatio::percent(0).first_percent(), 1);
    assert_eq!(SplitRatio::percent(1).first_percent(), 1);
    assert_eq!(SplitRatio::percent(50).first_percent(), 50);
    assert_eq!(SplitRatio::percent(99).first_percent(), 99);
    assert_eq!(SplitRatio::percent(100).first_percent(), 99);
    assert_eq!(SplitRatio::percent(255).first_percent(), 99);
    assert_eq!(SplitRatio::HALF.first_percent(), 50);
    assert_eq!(SplitRatio::HALF, SplitRatio::percent(50));
    assert_eq!(
        SplitRatio::percent(0),
        SplitRatio::percent(1),
        "0 与 1 归一后相同"
    );

    let state = SplitState::new(SplitRatio::percent(25));
    assert_close(state.first_fraction(), 0.25);
    let shared = state.clone();
    assert_close(shared.first_fraction(), 0.25);
    // 公开复位：保持/回到初始比例；共享克隆读到同一份状态。
    state.reset();
    assert_close(shared.first_fraction(), 0.25);
    let half = SplitState::new(SplitRatio::HALF);
    assert_close(half.first_fraction(), 0.5);
    let clamped_low = SplitState::new(SplitRatio::percent(0));
    assert_close(clamped_low.first_fraction(), 0.01);
    let clamped_high = SplitState::new(SplitRatio::percent(100));
    assert_close(clamped_high.first_fraction(), 0.99);
}

#[test]
fn size_rule_and_fill_weight_share_the_existing_box_types() {
    // 布局宽度/高度参数复用 Box 的 SizeRule 与 FillWeight；0 权重归一为 1。
    let rule = SizeRule::fill(FillWeight::new(0));
    assert_eq!(rule, SizeRule::fill(FillWeight::ONE));
    assert_eq!(SizeRule::hug(), SizeRule::Hug);
    assert_eq!(
        SizeRule::fixed(tokens::SPACE_4),
        SizeRule::Fixed(tokens::SPACE_4)
    );
    let filled: Element<()> = VStack::new()
        .width(SizeRule::fill(FillWeight::new(0)))
        .into();
    assert!(filled.validate().is_ok());
}
