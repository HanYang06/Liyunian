#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]
//! 排版核心（目录/覆盖、字体选择、emoji 呈现路由与 Text 构建器）的真实资产测试。
//!
//! 字体目录直接解析仓库 assets/fonts/ 的 13 个 TTF（不复制、不硬编码系统字体），主题用真实
//! themes/ 通过 gelv-theme 准备。布局算法与 mock shaper 在 tests/typography_layout.rs。

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::typography::{
    FontCatalog, FontSource, RunKind, ShapeRequest, ShapeResult, Shaper, TextRole, TextTone,
    TypographyDiagnostic, is_emoji_presentation_cluster, plan_text_runs, resolve_text_style,
    segment_text,
};
use gelv_ui::{Text, TextAlign, TextOverflow, TextWrap, Theme, tokens};

const FIXTURES: [&str; 13] = [
    "❤️",
    "⚠️",
    "☀️",
    "1️⃣",
    "🇨🇳",
    "👍🏽",
    "👨‍👩‍👧‍👦",
    "🧑‍💻",
    "⭐",
    "✅",
    "❌",
    "✓",
    "❤",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn assets_dir() -> PathBuf {
    repo_root().join("assets").join("fonts")
}

fn catalog() -> &'static FontCatalog {
    static CATALOG: OnceLock<FontCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        FontCatalog::from_bundled_dir(assets_dir()).expect("assets/fonts 应能构建字体目录")
    })
}

fn theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("真实主题应能准备 Light")
    })
}

#[test]
fn real_catalog_parses_all_bundled_fonts_without_system_fonts() {
    let catalog = catalog();
    assert_eq!(catalog.len(), 13, "当前打包 13 个 TTF");
    assert_eq!(
        catalog.family_names(),
        vec![
            "Inter",
            "JetBrains Mono",
            "Noto Emoji",
            "Noto Sans Math",
            "Noto Sans SC",
            "Noto Sans Symbols 2",
            "Twemoji Mozilla",
        ]
    );
    assert_eq!(catalog.weights("Inter"), vec![400, 500, 600]);
    assert_eq!(catalog.weights("Noto Sans SC"), vec![400, 500, 600]);
    assert_eq!(catalog.weights("JetBrains Mono"), vec![400, 500, 600]);
    for single in [
        "Noto Emoji",
        "Noto Sans Math",
        "Noto Sans Symbols 2",
        "Twemoji Mozilla",
    ] {
        assert_eq!(catalog.weights(single), vec![400], "{single} 只有 400");
    }
    // 不硬编码也不加入系统字体：目录里只有 assets/fonts 的打包族。
    for system in [
        "Segoe UI",
        "Segoe UI Symbol",
        "Segoe UI Emoji",
        "Microsoft YaHei UI",
        "SimSun-ExtB",
        "Consolas",
    ] {
        assert!(
            !catalog.contains_family(system),
            "目录不得包含系统字体 {system}"
        );
    }
    for face in catalog.faces() {
        assert!(face.is_bundled(), "目录扫描结果都应是打包来源");
        assert!(
            !face.coverage().is_empty(),
            "{} 应有 cmap 覆盖",
            face.family()
        );
        assert!(
            face.coverage().codepoint_count() > 1000,
            "{} 覆盖过少",
            face.family()
        );
        let FontSource::Bundled { file } = face.source() else {
            panic!("from_bundled_dir 的来源必须是 Bundled");
        };
        assert!(
            file.to_ascii_lowercase().ends_with(".ttf"),
            "来源标签应是相对路径: {file}"
        );
    }
    assert_eq!(
        catalog
            .face("Inter", 400)
            .expect("Inter Regular")
            .source()
            .label(),
        "inter/Inter-Regular.ttf"
    );
    assert_eq!(
        catalog
            .face("Twemoji Mozilla", 400)
            .expect("Twemoji")
            .source()
            .label(),
        "twemoji-mozilla/Twemoji.Mozilla.ttf"
    );
    // 能力事实：Twemoji 是 COLR 彩色但没有无 VS16 的 keycap 连字；Noto Emoji 单色但有 keycap 连字。
    let twemoji = catalog
        .face("Twemoji Mozilla", 400)
        .expect("Twemoji Mozilla");
    let noto_emoji = catalog.face("Noto Emoji", 400).expect("Noto Emoji");
    assert!(twemoji.has_color_layers(), "Twemoji 应有 COLR 彩色层");
    assert!(
        !twemoji.supports_keycap(),
        "Twemoji 的 keycap 连字依赖 FE0F，DirectWrite 下不可用"
    );
    assert!(!noto_emoji.has_color_layers(), "Noto Emoji 是单色轮廓");
    assert!(
        noto_emoji.supports_keycap(),
        "Noto Emoji 有无 VS16 的 keycap 连字"
    );
    // 中文能力：只有 Noto Sans SC（与相关 CJK 字体）具备汉字覆盖。
    assert!(
        catalog
            .face("Noto Sans SC", 400)
            .expect("noto sc")
            .is_cjk_capable()
    );
    assert!(!catalog.face("Inter", 400).expect("inter").is_cjk_capable());
    assert!(
        !catalog
            .face("JetBrains Mono", 400)
            .expect("jb mono")
            .is_cjk_capable()
    );
    assert!(!twemoji.is_cjk_capable());
}

#[test]
fn real_font_coverage_facts_match_the_probe() {
    let catalog = catalog();
    let twemoji = catalog
        .face("Twemoji Mozilla", 400)
        .expect("Twemoji Mozilla");
    let noto_emoji = catalog.face("Noto Emoji", 400).expect("Noto Emoji");
    let noto_sc = catalog.face("Noto Sans SC", 400).expect("Noto Sans SC");

    // Twemoji：缺 keycap 合成能力与部分较新 emoji；Noto Emoji 有 keycap 与 Emoji 15 代的新字符。
    let keycap = "1️⃣";
    assert!(
        twemoji.coverage().covers("1\u{20E3}"),
        "Twemoji 的原始 cmap 有数字与键帽组合符"
    );
    assert!(
        !twemoji.covers_emoji_cluster(keycap),
        "Twemoji 不能合成 keycap（缺无 VS16 连字）"
    );
    assert!(
        noto_emoji.covers_emoji_cluster(keycap),
        "Noto Emoji 能合成 keycap"
    );
    assert!(twemoji.covers_emoji_cluster("❤️"));
    assert!(noto_emoji.covers_emoji_cluster("❤️"));
    assert!(
        twemoji.covers_emoji_cluster("👨‍👩‍👧‍👦"),
        "Twemoji 覆盖 ZWJ 家庭序列"
    );
    assert!(twemoji.covers_emoji_cluster("👍🏽"));
    assert!(twemoji.covers_emoji_cluster("🇨🇳"));

    // 较新 emoji：🩷 U+1FA77（Emoji 15.0）Twemoji 缺、Noto Emoji 有；🫩 U+1FAE9（Emoji 16.0）两者都缺。
    assert!(!twemoji.coverage().contains('🩷'));
    assert!(noto_emoji.coverage().contains('🩷'));
    assert!(!twemoji.coverage().contains('🫩'));
    assert!(!noto_emoji.coverage().contains('🫩'));
    for face in catalog.faces() {
        assert!(
            !face.coverage().contains('🫩'),
            "🫩 应没有打包族覆盖（用于系统兜底测试）: {}",
            face.family()
        );
        assert!(
            !face.coverage().contains('\u{10FFFD}'),
            "U+10FFFD 应没有打包族覆盖: {}",
            face.family()
        );
    }
    // ✓ 不是 emoji 字体覆盖项，也不属于默认 emoji 呈现。
    assert!(!twemoji.coverage().contains('✓'));
    assert!(!noto_emoji.coverage().contains('✓'));
    // 中文只在 CJK 字体里。
    assert!(noto_sc.coverage().contains('理'));
    assert!(
        !catalog
            .face("Inter", 400)
            .expect("inter")
            .coverage()
            .contains('理')
    );
    // 其他族基本信息：覆盖范围与字重数量与真实资产一致。
    assert!(noto_emoji.coverage().codepoint_count() >= 1400);
    assert!(twemoji.coverage().codepoint_count() >= 1400);
    assert!(noto_sc.coverage().codepoint_count() >= 30_000);
}

#[test]
fn catalog_builder_accepts_bytes_and_rejects_bad_or_duplicate_fonts() {
    let inter_bytes =
        std::fs::read(assets_dir().join("inter/Inter-Regular.ttf")).expect("read Inter");
    let custom = FontCatalog::builder()
        .add_bundled(&inter_bytes, "custom/Inter-Regular.ttf")
        .expect("valid ttf")
        .build();
    assert_eq!(custom.len(), 1);
    let real_face = catalog().face("Inter", 400).expect("real Inter");
    let custom_face = custom.face("Inter", 400).expect("custom Inter");
    assert_eq!(custom_face.family(), "Inter");
    assert_eq!(custom_face.weight(), 400);
    assert_eq!(
        custom_face.coverage(),
        real_face.coverage(),
        "builder 与目录扫描得到相同覆盖"
    );
    assert_eq!(custom_face.source().label(), "custom/Inter-Regular.ttf");
    assert!(custom_face.is_bundled());

    // 重复族/字重被拒绝。
    let duplicate = FontCatalog::builder()
        .add_bundled(&inter_bytes, "a/Inter-Regular.ttf")
        .expect("first")
        .add_bundled(&inter_bytes, "b/Inter-Regular.ttf");
    assert!(matches!(
        duplicate,
        Err(gelv_ui::typography::TypographyError::InvalidFont { .. })
    ));

    // 非法字节被拒绝。
    let invalid = FontCatalog::builder().add_bundled(b"not a font", "bad.ttf");
    assert!(matches!(
        invalid,
        Err(gelv_ui::typography::TypographyError::InvalidFont { .. })
    ));

    // 外部来源可以放进目录观察，但不算打包族（不参与权重/主字体选择）。
    let external = FontCatalog::builder()
        .add_external(&inter_bytes, "runtime")
        .expect("valid external")
        .build();
    assert!(external.contains_family("Inter"));
    assert!(external.weights("Inter").is_empty());
    assert!(external.face("Inter", 400).is_none());
    assert!(
        matches!(external.faces()[0].source(), FontSource::External { label } if label == "runtime")
    );

    // 不存在/空目录报错，不偷偷落系统字体。
    let missing = FontCatalog::from_bundled_dir(repo_root().join("assets/does-not-exist"));
    assert!(matches!(
        missing,
        Err(gelv_ui::typography::TypographyError::Io { .. })
    ));
    let empty_dir = std::env::temp_dir().join(format!("gelv-empty-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty_dir);
    std::fs::create_dir_all(&empty_dir).expect("create temp dir");
    let empty = FontCatalog::from_bundled_dir(&empty_dir);
    let _ = std::fs::remove_dir_all(&empty_dir);
    assert!(matches!(
        empty,
        Err(gelv_ui::typography::TypographyError::NoFonts { .. })
    ));
}

#[test]
fn segmentation_keeps_graphemes_whole_and_classifies_emoji_presentation() {
    for emoji in [
        "❤️",
        "⚠️",
        "☀️",
        "1️⃣",
        "🇨🇳",
        "👍🏽",
        "👨‍👩‍👧‍👦",
        "🧑‍💻",
        "⭐",
        "✅",
        "❌",
        "😀",
        "🫠",
    ] {
        let clusters = segment_text(emoji);
        assert_eq!(
            clusters.len(),
            1,
            "{emoji} 应是一个用户感知字符: {clusters:?}"
        );
        assert!(clusters[0].emoji, "{emoji} 应按 emoji 呈现路由");
        assert!(!clusters[0].newline);
        assert_eq!(clusters[0].text, emoji);
        assert_eq!((clusters[0].start, clusters[0].end), (0, emoji.len()));
        assert!(is_emoji_presentation_cluster(emoji));
    }
    for text in ["✓", "❤", "⚠", "☀", "1", "a", "理", "，", "。"] {
        assert!(
            !is_emoji_presentation_cluster(text),
            "{text:?} 应保持文字呈现"
        );
        let clusters = segment_text(text);
        assert_eq!(clusters.len(), 1);
        assert!(!clusters[0].emoji);
    }
    // 默认 emoji 呈现、带 VS16、VS15 文字呈现、keycap（有无 VS16）与组合音标。
    assert!(is_emoji_presentation_cluster("😀"));
    assert!(is_emoji_presentation_cluster("❤\u{FE0F}"));
    assert!(!is_emoji_presentation_cluster("❤\u{FE0E}"));
    assert!(is_emoji_presentation_cluster("1\u{20E3}"));
    assert!(is_emoji_presentation_cluster("1\u{FE0F}\u{20E3}"));
    assert!(!is_emoji_presentation_cluster("#"));
    assert!(is_emoji_presentation_cluster("#️⃣"));
    assert!(
        !is_emoji_presentation_cluster("a\u{200D}b"),
        "普通字母的 ZWJ 不是 emoji 序列"
    );
    assert!(!is_emoji_presentation_cluster("e\u{301}"));
    let combining = segment_text("e\u{301}a");
    assert_eq!(combining.len(), 2, "组合音标与基字符同簇");
    assert_eq!(combining[0].text, "e\u{301}");
    // 换行簇与 CRLF。
    let lines = segment_text("a\r\nb\n");
    assert_eq!(lines.len(), 4);
    assert!(lines[1].newline && lines[1].text == "\r\n");
    assert!(lines[3].newline && lines[3].text == "\n");
    assert!(segment_text("").is_empty());
    let all = FIXTURES.concat();
    let clusters = segment_text(&all);
    assert_eq!(clusters.len(), 13, "13 个夹具应各是一个簇");
}

#[test]
fn real_theme_emoji_fixtures_route_through_the_emoji_stack() {
    let catalog = catalog();
    let theme = theme();
    for fixture in FIXTURES {
        let plan = plan_text_runs(catalog, theme, TextRole::Body, TextTone::Primary, fixture);
        assert_eq!(
            plan.runs.len(),
            1,
            "{fixture}: 应合成一个运行: {:?}",
            plan.runs
        );
        let run = &plan.runs[0];
        assert_eq!(run.text, fixture);
        assert_eq!((run.start, run.end), (0, fixture.len()));
        assert!(run.bundled && !run.fallback, "{fixture}: 应有打包族覆盖");
        assert_eq!(run.size, 14.0);
        assert_eq!(run.line_height, 22.0);
        assert_eq!(run.tracking, 0.0);
        assert_eq!(run.color_token.key(), "color.text.primary");
        if matches!(fixture, "✓" | "❤") {
            assert_eq!(run.kind, RunKind::Text, "{fixture}: 默认文字呈现走 UI 栈");
            assert_eq!(run.family, "Inter", "{fixture}: UI 字体族");
            assert_eq!(run.weight, 400);
        } else {
            assert_eq!(run.kind, RunKind::Emoji, "{fixture}: 整体走 font.emoji");
            assert_eq!(run.weight, 400, "{fixture}: emoji 运行固定 400 字重");
            assert_eq!(run.requested_weight, 400);
            let expected = if fixture == "1️⃣" {
                "Noto Emoji"
            } else {
                "Twemoji Mozilla"
            };
            assert_eq!(run.family, expected, "{fixture}: 期望 {expected}");
        }
    }
    // Mono 角色：纯文字走 JetBrains Mono，emoji 仍走 emoji 栈。
    let mono_plan = plan_text_runs(catalog, theme, TextRole::Code, TextTone::Primary, "a✓❤❤️1️⃣");
    let mono_runs: Vec<(&str, &str, RunKind)> = mono_plan
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.family.as_str(), run.kind))
        .collect();
    assert_eq!(
        mono_runs,
        vec![
            ("a✓", "JetBrains Mono", RunKind::Text),
            // 不带 VS16 的 ❤ 是文字呈现，仍走 UI/Mono 文字链；JetBrains Mono 不含它，按覆盖回退到符号字体。
            ("❤", "Noto Sans Symbols 2", RunKind::Text),
            ("❤️", "Twemoji Mozilla", RunKind::Emoji),
            ("1️⃣", "Noto Emoji", RunKind::Emoji),
        ],
        "Mono 栈文字走 JetBrains Mono，emoji 走 font.emoji"
    );
    assert!(mono_plan.runs[0].size == 13.0 && mono_plan.runs[0].line_height == 20.0);
    assert_eq!(mono_plan.style.requested_weight, 400);
    assert!(
        mono_plan.diagnostics.is_empty(),
        "这些簇都有精确字重，不应有诊断: {:?}",
        mono_plan.diagnostics
    );
}

#[test]
fn heading_emoji_runs_are_fixed_to_400_while_text_keeps_600() {
    let catalog = catalog();
    let theme = theme();
    let text = "理与念 ❤️ 1️⃣ ✓";
    let plan = plan_text_runs(catalog, theme, TextRole::Heading, TextTone::Primary, text);
    let summary: Vec<(&str, &str, u16, u16, RunKind)> = plan
        .runs
        .iter()
        .map(|run| {
            (
                run.text.as_str(),
                run.family.as_str(),
                run.weight,
                run.requested_weight,
                run.kind,
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("理与念", "Noto Sans SC", 600, 600, RunKind::Text),
            (" ", "Inter", 600, 600, RunKind::Text),
            ("❤️", "Twemoji Mozilla", 400, 400, RunKind::Emoji),
            (" ", "Inter", 600, 600, RunKind::Text),
            ("1️⃣", "Noto Emoji", 400, 400, RunKind::Emoji),
            // 空格与 ✓ 同属 Inter/600 且连续，合并成一个文字运行。
            (" ✓", "Inter", 600, 600, RunKind::Text),
        ]
    );
    assert!(plan.runs[0].size == 22.0 && plan.runs[0].line_height == 32.0);
    assert!(
        plan.diagnostics.is_empty(),
        "不应有字重替代: {:?}",
        plan.diagnostics
    );
    // 用 Text 构建器的 plan 与直接调用一致。
    let text_plan = Text::heading(text).plan(catalog, theme);
    assert_eq!(text_plan, plan);
}

#[test]
fn mixed_scripts_route_cjk_to_noto_sans_sc_and_never_through_inter() {
    let catalog = catalog();
    let theme = theme();
    let text = "你好，世界。Hello，world！理与念 123 ——……";
    let plan = plan_text_runs(catalog, theme, TextRole::Body, TextTone::Primary, text);
    let family_of = |slice: &str| -> &str {
        let start = text.find(slice).expect("substring exists");
        plan.runs
            .iter()
            .find(|run| run.start <= start && start < run.end)
            .map_or_else(
                || panic!("no run covers {slice:?}"),
                |run| run.family.as_str(),
            )
    };
    for cjk in ["你好", "，", "世界。", "！", "理与念"] {
        assert_eq!(family_of(cjk), "Noto Sans SC", "{cjk} 必须落在中文回退字体");
    }
    for latin in ["Hello", "world", "123"] {
        assert_eq!(family_of(latin), "Inter", "{latin} 应走拉丁主字体");
    }
    // 全角标点与中文标点不能塞进 Inter：逐簇检查每个 CJK 码点所属运行的族。
    for cluster in segment_text(text) {
        let head = cluster.text.chars().next().expect("non-empty cluster");
        let is_cjk = matches!(
            head as u32,
            0x3000..=0x30FF | 0x4E00..=0x9FFF | 0xFF00..=0xFFEF
        );
        if !is_cjk {
            continue;
        }
        let run = plan
            .runs
            .iter()
            .find(|run| run.start <= cluster.start && cluster.start < run.end)
            .expect("cluster covered by a run");
        assert_eq!(
            run.family, "Noto Sans SC",
            "CJK 簇 {:?} 不能走 {}",
            cluster.text, run.family
        );
        assert_eq!(run.kind, RunKind::Text);
    }
    // Mono 角色：中文仍回退 Noto Sans SC，拉丁走 JetBrains Mono。
    let mono = plan_text_runs(
        catalog,
        theme,
        TextRole::Code,
        TextTone::Primary,
        "理与念 abc，。",
    );
    let mono_family = |slice: &str| -> String {
        let start = "理与念 abc，。".find(slice).expect("substring");
        mono.runs
            .iter()
            .find(|run| run.start <= start && start < run.end)
            .map(|run| run.family.clone())
            .expect("run")
    };
    assert_eq!(mono_family("理与念"), "Noto Sans SC");
    assert_eq!(mono_family("abc"), "JetBrains Mono");
    assert_eq!(mono_family("，。"), "Noto Sans SC");
}

#[test]
fn newer_emoji_fall_back_to_noto_emoji_then_system_stack_entry() {
    let catalog = catalog();
    let theme = theme();
    // 🫠 Emoji 14 在 Twemoji 里；🩷 Emoji 15.0 与 🫨 Emoji 15.0 只在 Noto Emoji；🫩 Emoji 16.0 两者都缺。
    for (fixture, expected_family, bundled) in [
        ("🫠", "Twemoji Mozilla", true),
        ("🩷", "Noto Emoji", true),
        ("🫨", "Noto Emoji", true),
        ("🫩", "Segoe UI Emoji", false),
    ] {
        let plan = plan_text_runs(catalog, theme, TextRole::Body, TextTone::Primary, fixture);
        assert_eq!(plan.runs.len(), 1, "{fixture}");
        let run = &plan.runs[0];
        assert_eq!(run.kind, RunKind::Emoji, "{fixture}: 仍是 emoji 呈现序列");
        assert_eq!(run.family, expected_family, "{fixture}");
        assert_eq!(run.bundled, bundled, "{fixture}");
        assert_eq!(run.fallback, !bundled, "{fixture}");
        assert_eq!(run.weight, 400);
        if bundled {
            assert!(
                plan.diagnostics.is_empty(),
                "{fixture}: {:?}",
                plan.diagnostics
            );
        } else {
            assert_eq!(
                plan.diagnostics,
                vec![TypographyDiagnostic::MissingGlyph {
                    cluster: fixture.to_owned(),
                    fallback_family: "Segoe UI Emoji".to_owned(),
                }]
            );
        }
    }
}

#[test]
fn system_fallback_family_comes_from_the_theme_stack_not_hardcoded() {
    let catalog = catalog();
    let theme = theme();
    // 先证明 U+10FFFD 在所有打包族里都没有覆盖。
    assert!(
        catalog
            .faces()
            .iter()
            .all(|face| !face.coverage().contains('\u{10FFFD}'))
    );
    let plan = plan_text_runs(
        catalog,
        theme,
        TextRole::Body,
        TextTone::Primary,
        "\u{10FFFD}",
    );
    assert_eq!(plan.runs.len(), 1);
    let run = &plan.runs[0];
    assert_eq!(run.kind, RunKind::Text);
    assert!(!run.bundled && run.fallback);
    assert_eq!(run.weight, 400);
    // 兜底族应等于主题 font.ui 链里第一个不在字体目录中的族。
    let stack = theme.snapshot().get(tokens::FONT_UI);
    let expected = stack
        .families()
        .iter()
        .map(gelv_token::FontFamily::name)
        .find(|name| !catalog.contains_family(name))
        .expect("font.ui 链里有系统/通用族作为最终兜底");
    assert_eq!(run.family, expected);
    assert_eq!(
        plan.diagnostics,
        vec![TypographyDiagnostic::MissingGlyph {
            cluster: "\u{10FFFD}".to_owned(),
            fallback_family: expected.to_owned(),
        }]
    );
}

#[test]
fn weight_matching_picks_nearest_with_documented_tie_break_and_no_synthetic_bold() {
    let catalog = catalog();
    // 真目录上的最近字重与并列规则。
    for (requested, expected) in [
        (400, 400),
        (500, 500),
        (600, 600),
        (300, 400),
        (700, 600),
        (450, 400),
        (550, 600),
        (800, 600),
    ] {
        let face = catalog
            .face_for_weight("Inter", requested)
            .expect("Inter always mapped");
        assert_eq!(face.weight(), expected, "Inter requested {requested}");
    }
    assert_eq!(
        catalog
            .face_for_weight("Twemoji Mozilla", 600)
            .expect("twemoji")
            .weight(),
        400
    );
    assert_eq!(
        catalog
            .face_for_weight("Noto Emoji", 500)
            .expect("noto emoji")
            .weight(),
        400
    );
    assert!(catalog.face_for_weight("Segoe UI", 400).is_none());
    assert!(
        catalog.face_for_weight("Inter", 0).is_some(),
        "0 也走最近距离，不合成"
    );

    // 只有一个 400 字面的自定义目录：请求 500/600 时实际用 400，并产生去重的 WeightSubstituted 诊断。
    let inter_bytes =
        std::fs::read(assets_dir().join("inter/Inter-Regular.ttf")).expect("read Inter");
    let only_regular = FontCatalog::builder()
        .add_bundled(&inter_bytes, "only/Inter-Regular.ttf")
        .expect("valid")
        .build();
    let theme = theme();
    for (role, requested) in [
        (TextRole::Body, 400),
        (TextRole::Label, 500),
        (TextRole::Heading, 600),
    ] {
        let plan = plan_text_runs(&only_regular, theme, role, TextTone::Primary, "abcabc");
        assert_eq!(plan.runs.len(), 1, "连续同字体文本合并为一个运行");
        let run = &plan.runs[0];
        assert_eq!(
            (run.weight, run.requested_weight),
            (400, requested),
            "{role:?}"
        );
        if requested == 400 {
            assert!(plan.diagnostics.is_empty());
        } else {
            assert_eq!(
                plan.diagnostics,
                vec![TypographyDiagnostic::WeightSubstituted {
                    family: "Inter".to_owned(),
                    requested,
                    used: 400,
                }],
                "{role:?}: 多个簇只产生一条去重诊断"
            );
        }
        // 不合成粗体：实际字重永远是目录里存在的字面。
        assert!(only_regular.face("Inter", run.weight).is_some());
    }
}

#[test]
fn role_tokens_tones_and_real_type_styles_match_base_css() {
    let theme = theme();
    let expected_roles = [
        (
            TextRole::Heading,
            "type.heading",
            22.0,
            32.0,
            600,
            "color.text.primary",
        ),
        (
            TextRole::Title,
            "type.title",
            16.0,
            24.0,
            600,
            "color.text.primary",
        ),
        (
            TextRole::Body,
            "type.body",
            14.0,
            22.0,
            400,
            "color.text.primary",
        ),
        (
            TextRole::BodyStrong,
            "type.bodystrong",
            14.0,
            22.0,
            600,
            "color.text.primary",
        ),
        (
            TextRole::Label,
            "type.label",
            13.0,
            18.0,
            500,
            "color.text.primary",
        ),
        (
            TextRole::Caption,
            "type.caption",
            12.0,
            18.0,
            400,
            "color.text.primary",
        ),
        (
            TextRole::Code,
            "type.code",
            13.0,
            20.0,
            400,
            "color.text.primary",
        ),
    ];
    assert_eq!(TextRole::all().len(), 7);
    for (role, key, size, line_height, weight, color_key) in expected_roles {
        assert_eq!(role.token().key(), key);
        let style = resolve_text_style(theme, role, TextTone::Primary);
        assert_eq!(style.role, role);
        assert_eq!(style.tone, TextTone::Primary);
        assert_eq!(style.color_token.key(), color_key);
        assert_eq!(style.font_size, size, "{key} font_size");
        assert_eq!(style.line_height, line_height, "{key} line_height");
        assert_eq!(style.requested_weight, weight, "{key} font_weight");
        assert_eq!(style.tracking, 0.0, "{key} tracking");
    }
    let expected_tones = [
        (TextTone::Primary, "color.text.primary"),
        (TextTone::Secondary, "color.text.secondary"),
        (TextTone::Muted, "color.text.muted"),
        (TextTone::Disabled, "color.text.disabled"),
        (TextTone::Inverse, "color.text.inverse"),
        (TextTone::OnAccent, "color.text.onaccent"),
        (TextTone::Danger, "color.text.danger"),
    ];
    for (tone, key) in expected_tones {
        assert_eq!(tone.color_token().key(), key);
        let style = resolve_text_style(theme, TextRole::Body, tone);
        assert_eq!(style.color_token.key(), key);
        // 颜色 token 在真实快照里能取到值（ton 映射不是死 key）。
        let color: gelv_token::Color = theme.snapshot().get(tone.color_token());
        assert!(color.a() > 0.0, "{key} must resolve to a visible color");
    }
}

#[test]
fn text_builder_exposes_only_semantic_controls() {
    let cases = [
        (Text::heading("h"), TextRole::Heading),
        (Text::title("t"), TextRole::Title),
        (Text::body("b"), TextRole::Body),
        (Text::bodystrong("s"), TextRole::BodyStrong),
        (Text::label("l"), TextRole::Label),
        (Text::caption("c"), TextRole::Caption),
        (Text::code("x"), TextRole::Code),
    ];
    for (text, role) in cases {
        let request = text.request(None);
        assert_eq!(text.role(), role);
        assert_eq!(request.role, role);
        assert_eq!(request.tone, TextTone::Primary);
        assert_eq!(request.align, TextAlign::Start);
        assert_eq!(request.wrap, TextWrap::Word);
        assert_eq!(request.max_lines, None);
        assert_eq!(request.overflow, TextOverflow::Clip);
        assert!(request.preserve_newlines);
        assert_eq!(request.max_width, None);
    }
    let built = Text::body("正文")
        .tone(TextTone::Secondary)
        .align(TextAlign::Center)
        .wrap(TextWrap::Anywhere)
        .max_lines(3)
        .overflow(TextOverflow::Ellipsis);
    let request = built.request(Some(120.5));
    assert_eq!(built.content(), "正文");
    assert_eq!(request.text, "正文");
    assert_eq!(request.tone, TextTone::Secondary);
    assert_eq!(request.align, TextAlign::Center);
    assert_eq!(request.wrap, TextWrap::Anywhere);
    assert_eq!(request.max_lines, Some(3));
    assert_eq!(request.overflow, TextOverflow::Ellipsis);
    assert!(request.preserve_newlines);
    assert_eq!(request.max_width, Some(120.5));
    // max_lines(0) 夹到 1。
    assert_eq!(
        Text::body("x").max_lines(0).request(None).max_lines,
        Some(1)
    );
    // NoWrap 是单行标签：不保留换行符；Word/Anywhere 保留硬换行。
    assert!(
        !Text::body("x")
            .wrap(TextWrap::NoWrap)
            .request(None)
            .preserve_newlines
    );
    assert!(
        Text::body("x")
            .wrap(TextWrap::Word)
            .request(None)
            .preserve_newlines
    );
    assert!(
        Text::body("x")
            .wrap(TextWrap::Anywhere)
            .request(None)
            .preserve_newlines
    );
    // 语义构造器接受 impl Into<String>（&str 与 String 均可）。
    let owned = Text::title(String::from("拥有字符串"));
    assert_eq!(owned.content(), "拥有字符串");
    assert_eq!(owned.role(), TextRole::Title);
    assert_eq!(Text::caption("说明").content(), "说明");
    // Text::plan 只做字体计划。
    let plan = Text::body("你好 ❤️").plan(catalog(), theme());
    assert!(!plan.runs.is_empty());
    assert_eq!(plan.runs[0].family, "Noto Sans SC");
    assert!(
        plan.runs
            .iter()
            .any(|run| run.family == "Twemoji Mozilla" && run.kind == RunKind::Emoji)
    );
}

struct TinyShaper;

impl Shaper for TinyShaper {
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
        let width = request.text.chars().count() as f64 * request.size_dp * 0.5;
        ShapeResult {
            width,
            height: request.size_dp * 1.2,
            baseline: request.size_dp * 0.9,
        }
    }
}

#[test]
fn text_layout_through_real_theme_is_non_empty_for_emoji_and_cjk() {
    let catalog = catalog();
    let theme = theme();
    let mut shaper = TinyShaper;
    for fixture in FIXTURES {
        let text = Text::body(fixture);
        let layout = text
            .layout(&mut shaper, catalog, theme, Some(200.0))
            .expect("layout ok");
        assert_eq!(layout.lines.len(), 1, "{fixture}");
        assert!(
            layout.lines[0].width > 0.0,
            "{fixture}: emoji 不允许零宽空白"
        );
        assert_eq!(layout.lines[0].text, fixture);
        assert!(layout.lines[0].runs.iter().all(|run| !run.text.is_empty()));
    }
    let layout = Text::body("理与念 Hello ❤️ 1️⃣")
        .wrap(TextWrap::Word)
        .layout(&mut shaper, catalog, theme, Some(200.0))
        .expect("layout ok");
    assert!(!layout.lines.is_empty());
    let families: Vec<&str> = layout
        .lines
        .iter()
        .flat_map(|line| line.runs.iter().map(|run| run.family.as_str()))
        .collect();
    assert!(families.contains(&"Noto Sans SC"));
    assert!(families.contains(&"Inter"));
    assert!(families.contains(&"Twemoji Mozilla"));
    assert!(families.contains(&"Noto Emoji"));
}
#[test]
fn text_max_lines_zero_is_static_diagnostic_but_request_clamps() {
    let element: gelv_ui::Element<()> = gelv_ui::Text::body("x").max_lines(0).into();
    let error = element
        .validate()
        .expect_err("max_lines(0) 必须按契约静态校验失败");
    assert_eq!(error.message(), "Text 的 max_lines 必须 ≥ 1");
    // 直接 request（未经 Element 校验）仍把 0 按 1 行处理，非法值不进入行截断算法。
    assert_eq!(
        gelv_ui::Text::body("x")
            .max_lines(0)
            .request(None)
            .max_lines,
        Some(1)
    );
    assert!(
        gelv_ui::Element::<()>::from(gelv_ui::Text::body("x").max_lines(1))
            .validate()
            .is_ok()
    );
}
