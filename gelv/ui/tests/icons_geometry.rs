//! 图标纯 CPU 测试：只读几何表固定文本快照、闭集名字、尺寸 token 与边界不变量。
use std::fmt::Write as _;

use gelv_theme::ThemeProfile;
use gelv_ui::icons::{
    ICON_CANVAS, ICON_CENTER, ICON_CONTENT_MAX, ICON_CONTENT_MIN, ICON_STROKE_WIDTH, Icon,
    IconGeometry, IconPathCommand, IconShape, IconSize, icon_geometry,
};
use gelv_ui::{Icon as RootIcon, IconSize as RootIconSize, testing};

fn fmt_num(value: f64) -> String {
    // 整数坐标不带小数点（24、12），小数保留最短十进制（8.5）；与几何快照固定文本一致。
    format!("{value}")
}

fn format_geometry(icon: Icon) -> String {
    let geometry: &IconGeometry = icon_geometry(icon);
    let mut out = String::new();
    out.push_str(icon.name());
    out.push('\n');
    for shape in geometry.shapes {
        match shape {
            IconShape::StrokePath(commands) => {
                out.push_str("  stroke path:");
                for command in *commands {
                    match command {
                        IconPathCommand::MoveTo(x, y) => {
                            let _ = write!(out, " M{} {}", fmt_num(*x), fmt_num(*y));
                        }
                        IconPathCommand::LineTo(x, y) => {
                            let _ = write!(out, " L{} {}", fmt_num(*x), fmt_num(*y));
                        }
                        IconPathCommand::Close => out.push_str(" Z"),
                    }
                }
                out.push('\n');
            }
            IconShape::StrokeCircle { cx, cy, r } => {
                let _ = writeln!(
                    out,
                    "  stroke circle: ({}, {}) r={}",
                    fmt_num(*cx),
                    fmt_num(*cy),
                    fmt_num(*r)
                );
            }
            IconShape::FilledCircle { cx, cy, r } => {
                let _ = writeln!(
                    out,
                    "  filled circle: ({}, {}) r={}",
                    fmt_num(*cx),
                    fmt_num(*cy),
                    fmt_num(*r)
                );
            }
        }
    }
    let bounds = geometry.ink_bounds;
    let _ = writeln!(
        out,
        "  ink bounds: [{}..{}, {}..{}]",
        fmt_num(bounds.min_x),
        fmt_num(bounds.max_x),
        fmt_num(bounds.min_y),
        fmt_num(bounds.max_y)
    );
    out
}

fn snapshot() -> String {
    let mut out = format!(
        "constants: canvas={} content=[{},{}] stroke={} center=({}, {})\n",
        fmt_num(ICON_CANVAS),
        fmt_num(ICON_CONTENT_MIN),
        fmt_num(ICON_CONTENT_MAX),
        fmt_num(ICON_STROKE_WIDTH),
        fmt_num(ICON_CENTER.0),
        fmt_num(ICON_CENTER.1)
    );
    for icon in Icon::ALL {
        out.push_str(&format_geometry(icon));
    }
    out
}

/// 14 个图标的规范化几何固定文本快照（路径命令、圆与实心点、墨迹外接范围）。
const EXPECTED_SNAPSHOT: &str = r"constants: canvas=24 content=[2,22] stroke=2 center=(12, 12)
check
  stroke path: M5 12 L10 17 L19 7
  ink bounds: [4..20, 6..18]
minus
  stroke path: M5 12 L19 12
  ink bounds: [4..20, 11..13]
close
  stroke path: M6 6 L18 18
  stroke path: M18 6 L6 18
  ink bounds: [5..19, 5..19]
search
  stroke circle: (11, 11) r=7
  stroke path: M16 16 L20 20
  ink bounds: [3..21, 3..21]
plus
  stroke path: M5 12 L19 12
  stroke path: M12 5 L12 19
  ink bounds: [4..20, 4..20]
more-horizontal
  filled circle: (5, 12) r=2
  filled circle: (12, 12) r=2
  filled circle: (19, 12) r=2
  ink bounds: [3..21, 10..14]
chevron-down
  stroke path: M6 9 L12 15 L18 9
  ink bounds: [5..19, 8..16]
chevron-up
  stroke path: M6 15 L12 9 L18 15
  ink bounds: [5..19, 8..16]
chevron-left
  stroke path: M15 6 L9 12 L15 18
  ink bounds: [8..16, 5..19]
chevron-right
  stroke path: M9 6 L15 12 L9 18
  ink bounds: [8..16, 5..19]
info
  stroke circle: (12, 12) r=9
  filled circle: (12, 7.5) r=1.5
  stroke path: M12 12 L12 17
  ink bounds: [2..22, 2..22]
success
  stroke circle: (12, 12) r=9
  stroke path: M8 12 L11 15 L16 9
  ink bounds: [2..22, 2..22]
warning
  stroke path: M12 3 L21 21 L3 21 Z
  stroke path: M12 10 L12 12
  filled circle: (12, 16.5) r=1.5
  ink bounds: [2..22, 2..22]
error
  stroke circle: (12, 12) r=9
  stroke path: M8.5 8.5 L15.5 15.5
  stroke path: M15.5 8.5 L8.5 15.5
  ink bounds: [2..22, 2..22]
";

#[test]
fn geometry_snapshot_is_fixed_text() {
    let actual = snapshot();
    assert_eq!(EXPECTED_SNAPSHOT, actual);
}

#[test]
fn closed_set_and_root_exports_are_stable() {
    assert_eq!(Icon::ALL.len(), 14);
    let names: Vec<&str> = Icon::ALL.iter().map(|icon| icon.name()).collect();
    assert_eq!(
        names,
        vec![
            "check",
            "minus",
            "close",
            "search",
            "plus",
            "more-horizontal",
            "chevron-down",
            "chevron-up",
            "chevron-left",
            "chevron-right",
            "info",
            "success",
            "warning",
            "error",
        ]
    );
    for icon in Icon::ALL {
        assert_eq!(Icon::from_name(icon.name()), Some(icon));
        assert_eq!(icon_geometry(icon).icon, icon);
    }
    assert_eq!(Icon::from_name("not-an-icon"), None);
    // 根重导出与模块路径指向同一类型。
    let root: RootIcon = RootIcon::MoreHorizontal;
    assert_eq!(root, Icon::MoreHorizontal);
    let size: RootIconSize = RootIconSize::Lg;
    assert_eq!(size, IconSize::Lg);
}

#[test]
fn icon_sizes_resolve_from_theme_tokens_in_all_profiles() {
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        for (size, key, dp) in [
            (IconSize::Sm, "size.icon.sm", 16.0),
            (IconSize::Md, "size.icon.md", 20.0),
            (IconSize::Lg, "size.icon.lg", 24.0),
        ] {
            assert_eq!(size.token().key(), key);
            assert!((size.dp(&theme) - dp).abs() < 1e-9, "{profile:?} {size:?}");
        }
    }
}

#[test]
fn every_shape_stays_in_content_area_and_keeps_keyline_center() {
    for icon in Icon::ALL {
        let geometry = icon_geometry(icon);
        assert!(
            !geometry.shapes.is_empty(),
            "{} 必须至少有一个图元",
            icon.name()
        );
        let bounds = geometry.ink_bounds;
        assert!(bounds.min_x >= ICON_CONTENT_MIN && bounds.max_x <= ICON_CONTENT_MAX);
        assert!(bounds.min_y >= ICON_CONTENT_MIN && bounds.max_y <= ICON_CONTENT_MAX);
        assert!((f64::midpoint(bounds.min_x, bounds.max_x) - 12.0).abs() < 1e-9);
        assert!((f64::midpoint(bounds.min_y, bounds.max_y) - 12.0).abs() < 1e-9);
        // 所有路径点、圆心/半径都在 24×24 画布内（含描边外缘的墨迹范围已单独校验）。
        for shape in geometry.shapes {
            match shape {
                IconShape::StrokePath(commands) => {
                    for command in *commands {
                        if let IconPathCommand::MoveTo(x, y) | IconPathCommand::LineTo(x, y) =
                            command
                        {
                            assert!(
                                *x >= 0.0 && *x <= ICON_CANVAS && *y >= 0.0 && *y <= ICON_CANVAS
                            );
                        }
                    }
                }
                IconShape::StrokeCircle { cx, cy, r } => {
                    assert!(*cx - *r - 1.0 >= ICON_CONTENT_MIN - 1e-9);
                    assert!(*cx + *r + 1.0 <= ICON_CONTENT_MAX + 1e-9);
                    assert!(*cy - *r - 1.0 >= ICON_CONTENT_MIN - 1e-9);
                    assert!(*cy + *r + 1.0 <= ICON_CONTENT_MAX + 1e-9);
                }
                IconShape::FilledCircle { cx, cy, r } => {
                    assert!(*r >= 1.5 && *r <= 2.0);
                    assert!(*cx >= 2.0 && *cx <= 22.0 && *cy >= 2.0 && *cy <= 22.0);
                }
            }
        }
    }
}
