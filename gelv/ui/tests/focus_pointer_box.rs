#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::borrow_as_ptr
)]
//! 指针模型与 Box 命中测试的一致性测试：运行时用 `LaidOutBox::hit_test`（最终布局矩形 + 有效裁剪）解析出
//! 目标后把结果交给 [`PointerModel`]；本文件验证指针 hover/pressed/activate 与这套命中结果同源一致：
//! 重叠时命中最后绘制的最深子项、圆角不缩命中、margin 不命中、阴影不参与命中、clip 裁掉的部分不命中。

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::{LaidOutBox, Margin};
use gelv_ui::focus::{
    PointerButton, PointerEvent, PointerEventOut, PointerHit, PointerModel, PointerTargetId,
};
use gelv_ui::geometry::{Point, Size};
use gelv_ui::{Box, SizeRule, Theme, tokens};

/// 仓库真实浅色主题（不弹窗）。
fn theme() -> Theme {
    gelv_ui::testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 固定视口（dp）。
fn viewport() -> Size {
    Size::new(640.0, 480.0)
}

/// 把 `LaidOutBox::hit_test` 的命中节点映射回测试场景里的稳定 key——运行时把命中节点映射到运行时身份 key 的同构做法。
fn label_hit(
    root: &LaidOutBox,
    labels: &[(&str, &LaidOutBox)],
    hit: Option<&LaidOutBox>,
) -> Option<PointerTargetId> {
    let hit = hit?;
    for (name, node) in labels {
        if std::ptr::eq(*node, hit) {
            return Some(PointerTargetId::new(*name));
        }
    }
    if std::ptr::eq(root, hit) {
        return Some(PointerTargetId::new("root"));
    }
    panic!("hit_test 返回了未登记为目标的节点");
}

#[test]
fn pointer_targets_follow_laid_out_hit_test_with_overlapping_children_and_blank_root() {
    let theme = theme();
    let scene = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        )
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let laid = scene.layout(&theme, viewport());
    let under = &laid.children[0];
    let over = &laid.children[1];
    let labels = [("under", under), ("over", over)];

    // 重叠区：两个子项的命中矩形都包含它，hit_test 命中最后绘制的 over。
    let overlap = Point::new(
        over.geometry.border_box.origin.x + 2.0,
        over.geometry.border_box.origin.y + 2.0,
    );
    assert!(under.geometry.hit_rect.contains(overlap));
    assert!(over.geometry.hit_rect.contains(overlap));
    let hit = laid.hit_test(overlap);
    assert!(std::ptr::eq(hit.expect("重叠区命中"), over));
    let over_target = label_hit(&laid, &labels, hit).expect("over 目标");
    assert_eq!(over_target.as_str(), "over");

    // 仅 under 内的点（over 起点之前）：命中 under。
    let under_only = Point::new(
        under.geometry.border_box.origin.x + 1.0,
        under.geometry.border_box.origin.y + 1.0,
    );
    assert!(!over.geometry.hit_rect.contains(under_only));
    let hit = laid.hit_test(under_only);
    assert!(std::ptr::eq(hit.expect("under 命中"), under));
    assert_eq!(
        label_hit(&laid, &labels, hit).map(|id| id.as_str().to_owned()),
        Some("under".to_owned())
    );

    // 根盒内的空白处（两子项之外）：命中根盒。
    let blank = Point::new(
        laid.geometry.border_box.right() - 1.0,
        laid.geometry.border_box.origin.y + 1.0,
    );
    let hit = laid.hit_test(blank);
    assert!(std::ptr::eq(hit.expect("根盒命中"), &laid));
    let root_target = label_hit(&laid, &labels, hit).expect("root 目标");
    assert_eq!(root_target.as_str(), "root");

    // 根盒之外：没有命中 → 指针不应有 hover。
    let outside = Point::new(
        laid.geometry.border_box.right() + 5.0,
        laid.geometry.border_box.origin.y + 5.0,
    );
    assert!(laid.hit_test(outside).is_none());

    // 驱动指针模型：hover/pressed/activate 全部使用从 hit_test 解析出的同一个目标。
    let mut pointer = PointerModel::new();
    let outcome = pointer.handle(PointerEvent::Move {
        position: overlap,
        hit: Some(PointerHit::new(over_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&over_target));
    assert_eq!(
        outcome.events,
        vec![
            PointerEventOut::HoverEnter {
                target: over_target.clone()
            },
            PointerEventOut::StyleChanged(gelv_ui::focus::PointerStyle::Clickable),
        ]
    );
    let _ = pointer.handle(PointerEvent::Down {
        position: overlap,
        button: PointerButton::Primary,
        hit: Some(PointerHit::new(over_target.clone())),
    });
    assert_eq!(pointer.pressed(), Some(&over_target));
    assert_eq!(
        pointer.captured().map(|capture| capture.target.clone()),
        Some(over_target.clone())
    );
    let outcome = pointer.handle(PointerEvent::Up {
        position: overlap,
        button: PointerButton::Primary,
        hit: Some(PointerHit::new(over_target.clone())),
    });
    assert!(outcome.events.contains(&PointerEventOut::Activate {
        target: over_target.clone(),
        button: PointerButton::Primary,
    }));

    // 移到空白：指针 hover 跟随同一套命中解析（命中根盒）。
    let _ = pointer.handle(PointerEvent::Move {
        position: blank,
        hit: laid
            .hit_test(blank)
            .and_then(|hit| label_hit(&laid, &labels, Some(hit)))
            .map(PointerHit::new),
    });
    assert_eq!(pointer.hovered(), Some(&root_target));
    // 移出根盒：无命中 → hover 清除、样式回默认。
    let _ = pointer.handle(PointerEvent::Move {
        position: outside,
        hit: laid
            .hit_test(outside)
            .and_then(|hit| label_hit(&laid, &labels, Some(hit)))
            .map(PointerHit::new),
    });
    assert_eq!(pointer.hovered(), None);
    assert_eq!(
        pointer.pointer_style(),
        gelv_ui::focus::PointerStyle::Default
    );
}

#[test]
fn hit_test_clip_radius_margin_and_elevation_shape_pointer_targets() {
    let theme = theme();

    // 圆角不缩命中 + 阴影不参与命中：抬升卡片左上角（圆角外沿）仍命中卡片，border box 外不命中。
    let card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .radius(tokens::RADIUS_FULL)
        .elevation(tokens::ELEVATION_RAISED);
    let laid = card.layout(&theme, viewport());
    let corner = Point::new(
        laid.geometry.border_box.origin.x + 1.0,
        laid.geometry.border_box.origin.y + 1.0,
    );
    let hit = laid.hit_test(corner);
    assert!(
        std::ptr::eq(hit.expect("圆角外角仍命中"), &laid),
        "圆角不缩小命中范围"
    );
    let beyond = Point::new(
        laid.geometry.border_box.origin.x - 4.0,
        laid.geometry.border_box.origin.y + 10.0,
    );
    assert!(
        laid.hit_test(beyond).is_none(),
        "阴影不参与命中：border box 外不命中"
    );
    let mut pointer = PointerModel::new();
    let target = label_hit(&laid, &[], laid.hit_test(corner)).expect("卡片目标");
    let _ = pointer.handle(PointerEvent::Move {
        position: corner,
        hit: Some(PointerHit::new(target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&target));
    let _ = pointer.handle(PointerEvent::Move {
        position: beyond,
        hit: laid
            .hit_test(beyond)
            .and_then(|hit| label_hit(&laid, &[], Some(hit)))
            .map(PointerHit::new),
    });
    assert_eq!(pointer.hovered(), None, "阴影外沿不产生 hover");

    // margin 不属于命中区域：margin 区命中根盒，border box 内命中节点。
    let margined = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_7))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .margin(Margin::all(tokens::SPACE_2));
    let scene = Box::new().child(margined);
    let laid = scene.layout(&theme, viewport());
    let node = &laid.children[0];
    let border = node.geometry.border_box;
    assert!(
        border.origin.x >= 1.0 && border.origin.y >= 1.0,
        "margin 把 border box 推离原点"
    );
    let margin_point = Point::new(border.origin.x - 0.5, border.origin.y + 1.0);
    let hit = laid.hit_test(margin_point);
    assert!(
        std::ptr::eq(hit.expect("根盒命中"), &laid),
        "margin 不属于命中区域"
    );
    let inside = Point::new(border.origin.x + 1.0, border.origin.y + 1.0);
    let hit = laid.hit_test(inside);
    assert!(std::ptr::eq(hit.expect("节点命中"), node));
    let labels = [("node", node)];
    let mut pointer = PointerModel::new();
    let margin_target = label_hit(&laid, &labels, laid.hit_test(margin_point)).expect("根目标");
    assert_eq!(margin_target.as_str(), "root");
    let inside_target = label_hit(&laid, &labels, laid.hit_test(inside)).expect("节点目标");
    assert_eq!(inside_target.as_str(), "node");
    let _ = pointer.handle(PointerEvent::Move {
        position: margin_point,
        hit: Some(PointerHit::new(margin_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&margin_target));
    let _ = pointer.handle(PointerEvent::Move {
        position: inside,
        hit: Some(PointerHit::new(inside_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&inside_target));

    // 有效裁剪：子项溢出被 clip 裁掉的部分不命中子项（命中外层根盒）；padding 环命中父项；裁剪内命中子项。
    let clipped = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .padding(tokens::SPACE_3)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let scene = Box::new().child(clipped);
    let laid = scene.layout(&theme, viewport());
    let parent = &laid.children[0];
    let child = &parent.children[0];
    let clip_rect = parent
        .geometry
        .effective_clip
        .expect("clip(true) 有有效裁剪");
    // 裁剪内、子项可见部分：命中子项。
    let visible = Point::new(
        child.geometry.hit_rect.origin.x + 1.0,
        child.geometry.hit_rect.origin.y + 1.0,
    );
    assert!(clip_rect.contains(visible));
    let hit = laid.hit_test(visible);
    assert!(
        std::ptr::eq(hit.expect("子项命中"), child),
        "裁剪内命中子项"
    );
    // 被裁掉的溢出部分（父 border box 之外、子项 border box 内）：命中外层根盒而不是子项。
    let clipped_away = Point::new(
        child.geometry.border_box.right() - 2.0,
        child.geometry.border_box.origin.y + 2.0,
    );
    assert!(child.geometry.border_box.contains(clipped_away));
    assert!(!clip_rect.contains(clipped_away));
    let hit = laid.hit_test(clipped_away);
    assert!(
        std::ptr::eq(hit.expect("根盒命中"), &laid),
        "被 clip 裁掉的溢出部分不命中子项"
    );
    // 父的 padding/border 环：命中父项。
    let ring = Point::new(
        parent.geometry.border_box.origin.x + 0.5,
        parent.geometry.border_box.origin.y + 50.0,
    );
    let hit = laid.hit_test(ring);
    assert!(std::ptr::eq(hit.expect("父项命中"), parent));
    // 把命中结果交给指针模型：hover 跟随同一份结果；disabled 目标按未命中处理。
    let labels = [("parent", parent), ("child", child)];
    let mut pointer = PointerModel::new();
    let visible_target = label_hit(&laid, &labels, laid.hit_test(visible)).expect("child 目标");
    let clipped_target = label_hit(&laid, &labels, laid.hit_test(clipped_away)).expect("root 目标");
    let ring_target = label_hit(&laid, &labels, laid.hit_test(ring)).expect("parent 目标");
    assert_eq!(visible_target.as_str(), "child");
    assert_eq!(clipped_target.as_str(), "root");
    assert_eq!(ring_target.as_str(), "parent");
    let _ = pointer.handle(PointerEvent::Move {
        position: visible,
        hit: Some(PointerHit::new(visible_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&visible_target));
    let _ = pointer.handle(PointerEvent::Move {
        position: clipped_away,
        hit: Some(PointerHit::new(clipped_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&clipped_target));
    let _ = pointer.handle(PointerEvent::Move {
        position: ring,
        hit: Some(PointerHit::new(ring_target.clone())),
    });
    assert_eq!(pointer.hovered(), Some(&ring_target));
    let outcome = pointer.handle(PointerEvent::Move {
        position: visible,
        hit: Some(PointerHit::disabled("child")),
    });
    assert_eq!(pointer.hovered(), None, "disabled 目标不接收指针/不可命中");
    assert!(
        outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::HoverLeave { .. }))
    );
    assert_eq!(pointer.pressed(), None);
}
