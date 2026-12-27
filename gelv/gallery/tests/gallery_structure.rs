//! 陈列室结构、场景矩阵、更新逻辑与命令行参数的纯 CPU 测试（不开窗口）。
#![allow(clippy::assert_is_empty, clippy::doc_markdown, clippy::too_many_lines)]

use gelv_gallery::cli::{GalleryCli, help_text, listing_text};
use gelv_gallery::scene::{
    GalleryScale, GalleryScene, PROFILES, SectionId, scene_matrix, section_scenes,
};
use gelv_gallery::state::{MAX_EVENTS, Msg, apply_message, initial_state};
use gelv_gallery::view::view;
use gelv_theme::ThemeProfile;
use gelv_ui::ReducedMotion;

fn state(scene: GalleryScene) -> gelv_gallery::AppState {
    initial_state(scene, ReducedMotion::Reduced).expect("仓库真实主题必须能准备")
}

fn send(state: &mut gelv_gallery::AppState, message: Msg) {
    apply_message(state, message);
}

#[test]
fn sections_and_scales_are_enumerable_and_named_stably() {
    assert_eq!(SectionId::ALL.len(), 11);
    let mut names: Vec<&str> = SectionId::ALL
        .iter()
        .map(|section| section.name())
        .collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 11, "分节场景名唯一");
    let mut labels: Vec<&str> = SectionId::ALL
        .iter()
        .map(|section| section.label())
        .collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), 11, "分节中文标签唯一");
    for section in SectionId::ALL {
        assert_eq!(SectionId::from_name(section.name()), Some(section));
    }
    assert_eq!(SectionId::from_name("nope"), None);
    assert_eq!(
        GalleryScale::ALL.map(GalleryScale::percent),
        [100, 125, 150, 200]
    );
    assert_eq!(
        GalleryScale::ALL.map(GalleryScale::factor),
        [1.0, 1.25, 1.5, 2.0]
    );
    for scale in GalleryScale::ALL {
        assert_eq!(GalleryScale::from_name(scale.name()), Some(scale));
    }
    assert_eq!(GalleryScale::from_name("1.0"), None);
    assert_eq!(PROFILES.len(), 4);
}

#[test]
fn scene_matrix_covers_four_profiles_by_four_scales() {
    let matrix = scene_matrix();
    assert_eq!(matrix.len(), 16);
    let mut cells: Vec<String> = matrix.iter().map(GalleryScene::cell_name).collect();
    cells.sort();
    cells.dedup();
    assert_eq!(cells.len(), 16, "矩阵 cell 名唯一");
    for profile in PROFILES {
        for scale in GalleryScale::ALL {
            let cell = GalleryScene::new(profile, scale, SectionId::Overview);
            assert!(matrix.contains(&cell), "矩阵缺少 {profile:?}@{scale:?}");
            assert_eq!(
                cell.cell_name(),
                format!("{}-{}", profile.name(), scale.name())
            );
        }
    }
    assert_eq!(
        GalleryScene::new(ThemeProfile::Dark, GalleryScale::P150, SectionId::Actions)
            .section_case_name(),
        "section-actions-dark-150"
    );
    let sections = section_scenes();
    assert_eq!(sections.len(), SectionId::ALL.len());
    assert!(
        sections
            .iter()
            .map(|scene| scene.section)
            .eq(SectionId::ALL)
    );
    assert!(
        sections
            .iter()
            .all(|scene| scene.profile == ThemeProfile::Light && scene.scale == GalleryScale::P100)
    );
}

#[test]
fn every_section_view_validates_in_every_profile() {
    for profile in PROFILES {
        let mut current = state(GalleryScene::new(
            profile,
            GalleryScale::P100,
            SectionId::Overview,
        ));
        for section in SectionId::ALL {
            current.section = section;
            view(&current).validate().unwrap_or_else(|error| {
                panic!("{profile:?} 分节 {} view 校验失败：{error}", section.name())
            });
        }
    }
    // 缩放与减少动态效果只影响页头文案（页面几何由宿主注入的 UiScale 决定）；四档都校验一次。
    let mut current = state(GalleryScene::new(
        ThemeProfile::Light,
        GalleryScale::P100,
        SectionId::Overview,
    ));
    for scale in GalleryScale::ALL {
        current.scale = scale;
        view(&current).validate().expect("缩放切换后 view 可校验");
    }
    current.reduced_motion = ReducedMotion::Full;
    view(&current)
        .validate()
        .expect("完整动态效果下 view 可校验");
}

#[test]
fn update_navigates_controls_and_caps_event_log() {
    let mut current = state(GalleryScene::new(
        ThemeProfile::Light,
        GalleryScale::P100,
        SectionId::Overview,
    ));
    assert!(current.events.is_empty());
    send(&mut current, Msg::Show(SectionId::Colors));
    assert_eq!(current.section, SectionId::Colors);
    assert_eq!(current.events, vec!["切换到分节「颜色」"]);
    send(&mut current, Msg::Show(SectionId::Colors));
    assert_eq!(current.events.len(), 1, "切到当前分节不重复发事件");
    send(&mut current, Msg::Button("保存"));
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("按钮「保存」激活")
    );
    send(&mut current, Msg::IconButton("添加"));
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("图标按钮「添加」激活")
    );
    send(&mut current, Msg::Check(true));
    assert!(current.checked);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("复选框 → 已选")
    );
    send(&mut current, Msg::Switch(false));
    assert!(!current.switched);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("开关 → 关闭")
    );
    send(&mut current, Msg::RadioFreq(2));
    assert_eq!(current.radio_freq, 2);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("摘要频率 → 仅重要")
    );
    send(&mut current, Msg::RadioDensity(1));
    assert_eq!(current.radio_density, 1);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("视图密度 → 紧凑")
    );
    send(&mut current, Msg::DemoTab(1));
    assert_eq!(current.demo_tab, 1);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("示例标签页 → 1")
    );
    send(&mut current, Msg::ListRow(1));
    assert_eq!(current.row, 1);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("列表行 1 激活")
    );
    send(&mut current, Msg::VirtualRow(7));
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("虚拟列表项 8 激活")
    );
    send(&mut current, Msg::PopoverOpen(true));
    assert!(current.popover_open);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("Popover → 打开")
    );
    send(&mut current, Msg::MenuOpen(true));
    assert!(current.menu_open);
    send(&mut current, Msg::MenuSelect(1));
    assert!(!current.menu_open, "菜单选中后页面关闭菜单");
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("菜单选择 → 复制")
    );
    send(&mut current, Msg::DialogOpen(true));
    assert!(current.dialog_open);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("Dialog → 打开")
    );
    send(&mut current, Msg::SelectChange(1));
    assert_eq!(current.select_value, 1);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("Select → 每周")
    );
    send(&mut current, Msg::SelectOpen(true));
    assert!(current.select_open);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("Select → 打开")
    );
    send(&mut current, Msg::SelectChange(2));
    assert_eq!(current.select_value, 2);
    assert!(!current.select_open, "选中后页面同时关闭下拉");
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("Select → 每月")
    );
    send(&mut current, Msg::TextFieldChange);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("TextField 收件人 → 变更")
    );
    send(&mut current, Msg::TextFieldSubmit);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("TextField 收件人 → 提交")
    );
    send(&mut current, Msg::TextAreaChange);
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("TextArea 正文 → 变更")
    );
    for _ in 0..(MAX_EVENTS + 5) {
        send(&mut current, Msg::Button("循环"));
    }
    assert_eq!(current.events.len(), MAX_EVENTS, "事件日志封顶");
    assert_eq!(
        current.events.last().map(String::as_str),
        Some("按钮「循环」激活")
    );
}

#[test]
fn token_notes_resolve_real_theme_metrics_and_contrast() {
    let current = state(GalleryScene::new(
        ThemeProfile::Light,
        GalleryScale::P100,
        SectionId::Typography,
    ));
    let lines = &current.token_notes.metric_lines;
    assert_eq!(lines.len(), 5, "五类长度刻度行");
    assert!(
        lines[0].starts_with("间距 space")
            && lines[0].contains("5=16")
            && lines[0].contains("10=96")
    );
    assert!(lines[1].contains("control.md=32") && lines[1].contains("icon.lg=24"));
    assert!(
        lines[2].contains("3=6") || lines[2].contains("full="),
        "圆角行解析自真实主题：{}",
        lines[2]
    );
    assert!(lines[3].starts_with("线宽 border") && lines[3].contains("1=1"));
    assert!(lines[4].starts_with("响应式断点"));
    assert!(
        current.token_notes.contrast_line.contains("对比度通过"),
        "主题 prepare 对比度自检应通过：{}",
        current.token_notes.contrast_line
    );
}

#[test]
fn cli_parses_defaults_options_and_errors() {
    let defaults = GalleryCli::parse(Vec::<String>::new()).expect("默认参数");
    assert_eq!(defaults.profile, ThemeProfile::Light);
    assert_eq!(defaults.app_scale, GalleryScale::P100);
    assert_eq!(defaults.section, SectionId::Overview);
    assert_eq!(defaults.reduced_motion, ReducedMotion::Reduced);
    let custom = GalleryCli::parse(
        [
            "--profile",
            "dark",
            "--scale",
            "150",
            "--section",
            "actions",
            "--reduced-motion",
            "full",
        ]
        .map(str::to_owned),
    )
    .expect("完整参数");
    assert_eq!(custom.profile, ThemeProfile::Dark);
    assert_eq!(custom.app_scale, GalleryScale::P150);
    assert_eq!(custom.section, SectionId::Actions);
    assert_eq!(custom.reduced_motion, ReducedMotion::Full);
    assert!(!custom.list && !custom.help);
    assert!(GalleryCli::parse(["--list".to_owned()]).expect("list").list);
    assert!(GalleryCli::parse(["--help".to_owned()]).expect("help").help);
    for bad in [
        vec!["--profile"],
        vec!["--profile", "neon"],
        vec!["--scale", "133"],
        vec!["--section", "nope"],
        vec!["--reduced-motion", "maybe"],
        vec!["--unknown"],
    ] {
        assert!(GalleryCli::parse(bad.into_iter().map(str::to_owned)).is_err());
    }
}

#[test]
fn help_and_listing_cover_sections_cells_and_commands() {
    let help = help_text();
    assert!(help.contains("--profile") && help.contains("--scale") && help.contains("--section"));
    assert!(help.contains("--reduced-motion") && help.contains("--list"));
    let listing = listing_text();
    for section in SectionId::ALL {
        assert!(
            listing.contains(section.name()),
            "清单应含分节 {}",
            section.name()
        );
    }
    for cell in scene_matrix() {
        assert!(
            listing.contains(&cell.cell_name()),
            "清单应含矩阵 cell {}",
            cell.cell_name()
        );
    }
    for scene in section_scenes() {
        assert!(
            listing.contains(&scene.section_case_name()),
            "清单应含分节用例 {}",
            scene.section_case_name()
        );
    }
}
