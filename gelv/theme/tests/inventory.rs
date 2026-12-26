//! 必需语义角色清单的校核：族内容、key 语法、种类与作用域。

use gelv_theme::{Role, RoleFamily, RoleInventory, RoleInventoryError, RoleKind, RoleScope};

/// 按清单顺序取某个族的全部 key。
fn keys_of(inventory: &RoleInventory, family: RoleFamily) -> Vec<&'static str> {
    inventory.in_family(family).map(|role| role.key()).collect()
}

#[test]
#[allow(clippy::too_many_lines)]
fn standard_inventory_lists_every_documented_role() {
    let inventory = RoleInventory::standard();
    assert_eq!(inventory.len(), 106);
    assert_eq!(inventory.roles().len(), 106);
    assert!(!inventory.is_empty());

    // 颜色：与 theme-color lane 对齐的 42 个角色，顺序即清单顺序。
    assert_eq!(
        keys_of(&inventory, RoleFamily::Color),
        vec![
            "color.bg.canvas",
            "color.bg.surface",
            "color.bg.subtle",
            "color.bg.raised",
            "color.bg.overlay",
            "color.bg.modal",
            "color.bg.scrim",
            "color.bg.disabled",
            "color.text.primary",
            "color.text.secondary",
            "color.text.muted",
            "color.text.disabled",
            "color.text.inverse",
            "color.text.onaccent",
            "color.text.danger",
            "color.border.subtle",
            "color.border.default",
            "color.border.strong",
            "color.focus.ring",
            "color.focus.ringoffset",
            "color.accent.default",
            "color.accent.hover",
            "color.accent.pressed",
            "color.accent.onaccent",
            "color.danger.default",
            "color.danger.hover",
            "color.danger.pressed",
            "color.danger.on",
            "color.warning.default",
            "color.warning.on",
            "color.success.default",
            "color.success.on",
            "color.info.default",
            "color.info.on",
            "color.selection.background",
            "color.selection.text",
            "color.state.hover",
            "color.state.pressed",
            "color.state.selected",
            "color.state.disabled",
            "color.shadow.contact",
            "color.shadow.ambient",
        ]
    );

    // 度量、动效、层级、断点：文档初值对应的角色。
    assert_eq!(
        keys_of(&inventory, RoleFamily::Space),
        vec![
            "space.0", "space.1", "space.2", "space.3", "space.4", "space.5", "space.6", "space.7",
            "space.8", "space.9", "space.10",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Size),
        vec![
            "size.control.sm",
            "size.control.md",
            "size.control.lg",
            "size.icon.sm",
            "size.icon.md",
            "size.icon.lg",
            "size.hit.min",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Radius),
        vec![
            "radius.1",
            "radius.2",
            "radius.3",
            "radius.4",
            "radius.5",
            "radius.6",
            "radius.full",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Border),
        vec!["border.1", "border.2", "border.3"]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Opacity),
        vec![
            "opacity.0",
            "opacity.1",
            "opacity.2",
            "opacity.3",
            "opacity.4",
            "opacity.5",
            "opacity.6",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Motion),
        vec![
            "motion.duration.instant",
            "motion.duration.fast",
            "motion.duration.normal",
            "motion.duration.slow",
            "motion.duration.deliberate",
            "motion.easing.standard",
            "motion.easing.enter",
            "motion.easing.exit",
            "motion.easing.linear",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Layer),
        vec!["layer.base", "layer.popover", "layer.modal", "layer.toast"]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Layout),
        vec!["layout.breakpoint.compact", "layout.breakpoint.expanded",]
    );
    // 复合角色：字体、排版、抬升。
    assert_eq!(
        keys_of(&inventory, RoleFamily::Font),
        vec!["font.ui", "font.mono", "font.emoji"]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Type),
        vec![
            "type.heading",
            "type.title",
            "type.body",
            "type.bodystrong",
            "type.label",
            "type.caption",
            "type.code",
        ]
    );
    assert_eq!(
        keys_of(&inventory, RoleFamily::Elevation),
        vec![
            "elevation.flat",
            "elevation.raised",
            "elevation.overlay",
            "elevation.modal",
        ]
    );

    // 文档里的 camelCase 写法不是合法 key；清单只用全小写连写。
    for legacy in [
        "color.text.onAccent",
        "color.accent.onAccent",
        "color.focus.ringOffset",
        "type.bodyStrong",
    ] {
        assert!(
            inventory.get(legacy).is_none(),
            "{legacy} must not be a role"
        );
    }
    // border.hairline 是渲染适配层的保留语义，不是 KV 角色。
    assert!(inventory.get("border.hairline").is_none());
    // elevation.popover 已统一为 elevation.overlay。
    assert!(inventory.get("elevation.popover").is_none());
}

#[test]
fn every_role_has_valid_key_family_kind_and_scope() {
    let inventory = RoleInventory::standard();
    for role in inventory.iter() {
        // key 必须是合法 token key，首段必须是所属族的根。
        assert!(
            gelv_token::is_valid_key(role.key()),
            "{} is not a valid token key",
            role.key()
        );
        assert_eq!(role.key().split('.').next(), Some(role.family().root()));
        // 查找函数与清单一致。
        assert_eq!(
            inventory.get(role.key()).map(|found| found.key()),
            Some(role.key())
        );
        // 作用域与种类按族固定：颜色每个 profile 必填，其余共享。
        match role.family() {
            RoleFamily::Color => {
                assert_eq!(role.kind(), RoleKind::Color);
                assert_eq!(role.scope(), RoleScope::Profile);
                assert!(role.kind().has_converter());
            }
            RoleFamily::Space
            | RoleFamily::Size
            | RoleFamily::Radius
            | RoleFamily::Border
            | RoleFamily::Layout => {
                assert_eq!(role.kind(), RoleKind::Length);
                assert_eq!(role.scope(), RoleScope::Shared);
                assert!(role.kind().has_converter());
            }
            RoleFamily::Opacity | RoleFamily::Layer => {
                assert_eq!(role.kind(), RoleKind::Number);
                assert_eq!(role.scope(), RoleScope::Shared);
                assert!(role.kind().has_converter());
            }
            RoleFamily::Motion => {
                assert_eq!(role.scope(), RoleScope::Shared);
                assert!(role.kind().has_converter());
                if role.key().starts_with("motion.duration.") {
                    assert_eq!(role.kind(), RoleKind::Duration);
                } else {
                    assert_eq!(role.kind(), RoleKind::Easing);
                }
            }
            RoleFamily::Font => {
                assert_eq!(role.kind(), RoleKind::FontStack);
                assert_eq!(role.scope(), RoleScope::Shared);
                // 复合类型尚未进入 gelv-token，当前没有转换器。
                assert!(!role.kind().has_converter());
            }
            RoleFamily::Type => {
                assert_eq!(role.kind(), RoleKind::TextStyle);
                assert_eq!(role.scope(), RoleScope::Shared);
                assert!(!role.kind().has_converter());
            }
            RoleFamily::Elevation => {
                assert_eq!(role.kind(), RoleKind::Elevation);
                assert_eq!(role.scope(), RoleScope::Shared);
                assert!(!role.kind().has_converter());
            }
        }
    }
    // key 不能重复。
    let mut keys: Vec<&str> = inventory.iter().map(|role| role.key()).collect();
    let total = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), total);
}

#[test]
fn families_expose_stable_names_and_roots() {
    assert_eq!(
        RoleFamily::ALL.map(RoleFamily::name),
        [
            "color",
            "space",
            "size",
            "radius",
            "border",
            "opacity",
            "motion",
            "layer",
            "layout",
            "font",
            "type",
            "elevation",
        ]
    );
    for family in RoleFamily::ALL {
        assert_eq!(family.root(), family.name());
        assert_eq!(RoleFamily::from_root(family.root()), Some(family));
    }
    // 调色板等非语义命名空间不是族根。
    assert_eq!(RoleFamily::from_root("palette"), None);
    assert_eq!(RoleFamily::from_root("Color"), None);
}

#[test]
fn kinds_report_type_names_and_converter_availability() {
    for (kind, name, has_converter) in [
        (RoleKind::Color, "Color", true),
        (RoleKind::Length, "Length", true),
        (RoleKind::Number, "Number", true),
        (RoleKind::Duration, "Duration", true),
        (RoleKind::Easing, "Easing", true),
        (RoleKind::FontFamily, "FontFamily", true),
        (RoleKind::FontStack, "FontStack", false),
        (RoleKind::TextStyle, "TextStyle", false),
        (RoleKind::Elevation, "Elevation", false),
    ] {
        assert_eq!(kind.type_name(), name);
        assert_eq!(kind.has_converter(), has_converter);
    }
}

#[test]
fn injecting_an_extra_role_validates_key_family_and_duplicates() {
    let inventory = RoleInventory::standard();

    // key 语法不合法。
    let bad_key = Role::new(
        "color.Bad",
        RoleFamily::Color,
        RoleKind::Color,
        RoleScope::Shared,
    );
    assert_eq!(
        inventory.clone().try_with_extra(bad_key),
        Err(RoleInventoryError::InvalidKey { key: "color.Bad" })
    );

    // 首段与族不符。
    let bad_family = Role::new(
        "palette.brand",
        RoleFamily::Color,
        RoleKind::Color,
        RoleScope::Shared,
    );
    assert_eq!(
        inventory.clone().try_with_extra(bad_family),
        Err(RoleInventoryError::FamilyMismatch {
            key: "palette.brand",
            family: RoleFamily::Color,
        })
    );

    // 与已有角色重复。
    let duplicate = Role::new(
        "color.bg.canvas",
        RoleFamily::Color,
        RoleKind::Color,
        RoleScope::Profile,
    );
    assert_eq!(
        inventory.clone().try_with_extra(duplicate),
        Err(RoleInventoryError::DuplicateKey {
            key: "color.bg.canvas",
        })
    );

    // 合法的新角色可以登记进清单，并可通过 get 查到。
    let extra = Role::new(
        "radius.card",
        RoleFamily::Radius,
        RoleKind::Length,
        RoleScope::Shared,
    );
    let extended = inventory
        .clone()
        .try_with_extra(extra)
        .expect("extra role is valid");
    assert_eq!(extended.len(), 107);
    let found = extended
        .get("radius.card")
        .expect("extra role is registered");
    assert_eq!(found.family(), RoleFamily::Radius);
    assert_eq!(found.kind(), RoleKind::Length);
    assert_eq!(found.scope(), RoleScope::Shared);
    // 原清单不受影响。
    assert_eq!(inventory.len(), 106);
    assert!(inventory.get("radius.card").is_none());

    // 错误信息可读。
    assert!(
        RoleInventoryError::InvalidKey { key: "color.Bad" }
            .to_string()
            .contains("color.Bad")
    );
    assert!(
        RoleInventoryError::FamilyMismatch {
            key: "palette.brand",
            family: RoleFamily::Color,
        }
        .to_string()
        .contains("palette.brand")
    );
    assert!(
        RoleInventoryError::DuplicateKey {
            key: "color.bg.canvas"
        }
        .to_string()
        .contains("color.bg.canvas")
    );
}
