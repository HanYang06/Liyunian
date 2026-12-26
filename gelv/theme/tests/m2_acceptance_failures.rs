//! M2 独立验收（五）：真实主题改写后的失败路径——角色清单、改名残留、Token 预热、语义规则与源错误。
#![allow(clippy::float_cmp)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

mod m2_acceptance_support;

use gelv_theme::{
    RoleFamily, RoleIssue, RoleScope, SemanticRule, ThemeBundle, ThemeError, ThemeProfile,
    ThemeSource,
};
use gelv_token::Stage;

use m2_acceptance_support::{
    RealTheme, add_declaration, css_adapter, edit_once, read_file, real_bundle, repo_root,
    themes_dir,
};

/// 解包 `ThemeError::Roles`。
fn into_roles(error: ThemeError) -> gelv_theme::RoleReport {
    match error {
        ThemeError::Roles(report) => report,
        other => panic!("expected Roles error, got {other:?}"),
    }
}

/// 解包 `ThemeError::References`。
fn into_references(error: ThemeError) -> gelv_theme::ReferenceReport {
    match error {
        ThemeError::References(report) => report,
        other => panic!("expected References error, got {other:?}"),
    }
}

/// 解包 `ThemeError::Semantics`。
fn into_semantics(error: ThemeError) -> gelv_theme::SemanticsReport {
    match error {
        ThemeError::Semantics(report) => report,
        other => panic!("expected Semantics error, got {other:?}"),
    }
}

/// 解包 `ThemeError::Token`。
fn into_token(error: ThemeError) -> gelv_token::TokenError {
    match error {
        ThemeError::Token(token) => token,
        other => panic!("expected Token error, got {other:?}"),
    }
}

/// §3 角色清单失败路径：缺角色、只在 base、改名残留、未登记角色、禁止键都让 prepare 失败并带结构化报告。
#[test]
fn role_check_failures_on_edited_real_themes() {
    // 1) light profile 缺少一个配色角色 → Missing（Profile 作用域）。
    let mut theme = RealTheme::load();
    theme.light = edit_once(&theme.light, "  --color-bg-canvas: #f2f0eb;\n", "");
    let report = into_roles(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("missing color role must fail"),
    );
    assert_eq!(report.len(), 1, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            RoleIssue::Missing {
                profile: ThemeProfile::Light,
                key: "color.bg.canvas",
                scope: RoleScope::Profile,
            }
        ),
        "{}",
        report.issues()[0]
    );
    let display = report.to_string();
    assert!(display.starts_with("角色检查失败（1 项）"), "{display}");
    assert!(display.contains("[light]"), "{display}");
    assert!(display.contains("color.bg.canvas"), "{display}");
    // 其它 profile 不受 Light 的改动影响。
    assert!(theme.bundle().prepare(ThemeProfile::Dark).is_ok());

    // 2) 配色角色只写在 base 而 profile 没声明 → NotDeclaredInProfile（不允许从 base 回退）。
    let mut theme = RealTheme::load();
    theme.light = edit_once(&theme.light, "  --color-bg-canvas: #f2f0eb;\n", "");
    theme.base = add_declaration(&theme.base, "--color-bg-canvas: #f2f0eb;");
    let report = into_roles(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("color role declared only in base must not count"),
    );
    assert_eq!(report.len(), 1, "{report}");
    assert!(matches!(
        &report.issues()[0],
        RoleIssue::NotDeclaredInProfile {
            profile: ThemeProfile::Light,
            key: "color.bg.canvas",
        }
    ));
    assert!(
        report.to_string().contains("没有在 profile 源里声明"),
        "{report}"
    );

    // 3) light profile 角色改名：缺旧名 + 未登记新名，两问题按 key 排序。
    let mut theme = RealTheme::load();
    theme.light = edit_once(
        &theme.light,
        "  --color-bg-canvas: #f2f0eb;",
        "  --color-bg-canvass: #f2f0eb;",
    );
    let report = into_roles(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("renamed role must fail"),
    );
    assert_eq!(report.len(), 2, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            RoleIssue::Missing {
                key: "color.bg.canvas",
                ..
            }
        ),
        "{}",
        report.issues()[0]
    );
    assert!(
        matches!(
            &report.issues()[1],
            RoleIssue::UnknownRole {
                source,
                profile: Some(ThemeProfile::Light),
                key,
                family: RoleFamily::Color,
            } if source == "light" && key == "color.bg.canvass"
        ),
        "{}",
        report.issues()[1]
    );

    // 4) base 里出现未登记角色（语义命名空间）→ UnknownRole，来源记为 shared:base。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--space-11: 128dp;");
    let report = into_roles(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("unknown role in base must fail"),
    );
    assert_eq!(report.len(), 1, "{report}");
    assert!(matches!(
        &report.issues()[0],
        RoleIssue::UnknownRole {
            source,
            profile: None,
            key,
            family: RoleFamily::Space,
        } if source == "base" && key == "space.11"
    ));
    let display = report.to_string();
    assert!(display.contains("shared:base"), "{display}");
    assert!(display.contains("space.11"), "{display}");
    assert!(display.contains("`space` 族"), "{display}");

    // 5) border.hairline 是保留语义，写进 KV 直接 ForbiddenKey。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--border-hairline: 1dp;");
    let report = into_roles(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("border.hairline must be forbidden"),
    );
    assert_eq!(report.len(), 1, "{report}");
    assert!(matches!(
        &report.issues()[0],
        RoleIssue::ForbiddenKey {
            source,
            profile: None,
            key,
            reason,
        } if source == "base" && key == "border.hairline" && reason.contains("1 物理像素")
    ));
    assert!(report.to_string().contains("不得写进 KV"), "{report}");

    // 6) 额外共享源里的未登记角色同样被报出。
    let shared =
        ThemeSource::css_inline("extra", "extra.css", ":root { --font-extra: [\"Inter\"]; }");
    let report = into_roles(
        real_bundle()
            .with_shared_source(shared)
            .prepare(ThemeProfile::Light)
            .expect_err("unknown role in shared source must fail"),
    );
    assert_eq!(report.len(), 1, "{report}");
    assert!(matches!(
        &report.issues()[0],
        RoleIssue::UnknownRole {
            source,
            profile: None,
            key,
            family: RoleFamily::Font,
        } if source == "extra" && key == "font.extra"
    ));
    assert!(report.to_string().contains("shared:extra"), "{report}");

    // 配色角色从 base 覆盖但在 profile 里声明过：允许（base 覆盖值，profile 一一对应仍成立）。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--color-bg-canvas: #f2f0eb;");
    let prepared = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect("a color override in base is allowed when the profile also declares the role");
    assert_eq!(prepared.manifest().tokens().len(), 106);
}

/// 改名残留（References）与 Token 预热错误的阶段/字段/结构，全部通过改写真实主题文本触发。
#[test]
fn reference_and_token_layer_failures_on_edited_real_themes() {
    // 1) 颜色别名指向不存在的语义角色：Roles 全部存在，References 报 Unicode/UnknownRoleTarget。
    let mut theme = RealTheme::load();
    theme.light = edit_once(
        &theme.light,
        "  --color-text-inverse: var(--color-bg-surface);",
        "  --color-text-inverse: var(--color-bg-surfce);",
    );
    let report = into_references(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("typo in alias target must fail as reference residue"),
    );
    assert_eq!(report.checked(), 24, "{report}");
    assert_eq!(report.issues().len(), 1, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            gelv_theme::ReferenceIssue::UnknownRoleTarget { key, target, path, source }
                if key == "color.text.inverse"
                    && target == "color.bg.surfce"
                    && path == "$"
                    && source == "light"
        ),
        "{}",
        report.issues()[0]
    );
    let display = report.to_string();
    assert!(display.contains("color.text.inverse"), "{display}");
    assert!(display.contains("color.bg.surfce"), "{display}");
    assert!(display.contains("源 light"), "{display}");

    // 2) 复合值 elevation 的 surface 字段引用旧角色名：路径 $.surface。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),",
        "        surface: var(--color-bg-raisedd),",
    );
    let report = into_references(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("nested surface typo must be caught"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            gelv_theme::ReferenceIssue::UnknownRoleTarget { key, target, path, source }
                if key == "elevation.raised"
                    && target == "color.bg.raisedd"
                    && path == "$.surface"
                    && source == "base"
        ),
        "{}",
        report.issues()[0]
    );

    // 3) 阴影层列表里的颜色引用旧名：路径 $.shadow[1].color。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "spread: -2dp, color: var(--color-shadow-ambient))",
        "spread: -2dp, color: var(--color-shadow-ambientx))",
    );
    let report = into_references(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("nested shadow-layer color typo must be caught"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            gelv_theme::ReferenceIssue::UnknownRoleTarget { key, target, path, .. }
                if key == "elevation.raised"
                    && target == "color.shadow.ambientx"
                    && path == "$.shadow[1].color"
        ),
        "{}",
        report.issues()[0]
    );

    // 4) text-style 的 font_family 引用旧角色名：路径 $.font_family。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "    --type-body: text-style(\n        font_family: var(--font-ui),",
        "    --type-body: text-style(\n        font_family: var(--font-uix),",
    );
    let report = into_references(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("nested font_family typo must be caught"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    assert!(
        matches!(
            &report.issues()[0],
            gelv_theme::ReferenceIssue::UnknownRoleTarget { key, target, path, source }
                if key == "type.body"
                    && target == "font.uix"
                    && path == "$.font_family"
                    && source == "base"
        ),
        "{}",
        report.issues()[0]
    );

    // 5) 标量类型错误：错误原样包在 ThemeError::Token 里，阶段 Prepare、带 key 与期望类型。
    let mut theme = RealTheme::load();
    theme.base = edit_once(&theme.base, "    --space-0: 0dp;", "    --space-0: 12;");
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("wrong scalar type must fail token prepare"),
    );
    assert_eq!(error.stage(), Stage::Prepare, "{error}");
    assert_eq!(error.key(), Some("space.0"), "{error}");
    assert_eq!(error.field_path(), None, "{error}");
    assert_eq!(error.expected_type(), Some("Length"), "{error}");
    assert_eq!(error.raw_summary(), Some("number 12"), "{error}");
    assert_eq!(error.source(), Some("base"), "{error}");
    assert!(
        error.message().contains("expected a string value"),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .starts_with("[prepare] expected a string value"),
        "{error}"
    );

    // 6) 复合字段缺失：key type.heading、字段路径 tracking、原始值摘要。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        line_height: 32dp,\n        tracking: 0dp\n    );",
        "        line_height: 32dp\n    );",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("missing composite field must fail token prepare"),
    );
    assert_eq!(error.stage(), Stage::Prepare, "{error}");
    assert_eq!(error.key(), Some("type.heading"), "{error}");
    assert_eq!(error.field_path(), Some("tracking"), "{error}");
    assert_eq!(error.expected_type(), Some("TextStyle"), "{error}");
    assert_eq!(
        error.raw_summary(),
        Some("text-style with 4 field(s)"),
        "{error}"
    );
    assert!(
        error
            .message()
            .contains("missing required field `tracking`"),
        "{error}"
    );

    // 7) 复合字段类型不符：font_size 用 px。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "    --type-body: text-style(\n        font_family: var(--font-ui),\n        font_size: 14dp,",
        "    --type-body: text-style(\n        font_family: var(--font-ui),\n        font_size: 14px,",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("wrong composite field unit must fail"),
    );
    assert_eq!(error.stage(), Stage::Prepare, "{error}");
    assert_eq!(error.key(), Some("type.body"), "{error}");
    assert_eq!(error.field_path(), Some("font_size"), "{error}");
    assert_eq!(error.expected_type(), Some("TextStyle"), "{error}");
    assert_eq!(
        error.raw_summary(),
        Some("text-style with 5 field(s)"),
        "{error}"
    );
    assert!(error.message().contains("`dp` unit"), "{error}");

    // 8) 嵌套阴影字段非法：负 blur，字段路径 shadow[1].blur。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "offset_y: 4dp, blur: 12dp, spread: -2dp",
        "offset_y: 4dp, blur: -12dp, spread: -2dp",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("negative nested blur must fail"),
    );
    assert_eq!(error.stage(), Stage::Prepare, "{error}");
    assert_eq!(error.key(), Some("elevation.raised"), "{error}");
    assert_eq!(error.field_path(), Some("shadow[1].blur"), "{error}");
    assert_eq!(error.expected_type(), Some("Elevation"), "{error}");
    assert_eq!(
        error.raw_summary(),
        Some("elevation with 3 field(s)"),
        "{error}"
    );
    assert!(error.message().contains("must not be negative"), "{error}");

    // 9) 根类型标签不符：type.caption 写成 elevation，无字段路径。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "    --type-caption: text-style(\n        font_family: var(--font-ui),\n        font_size: 12dp,\n        font_weight: 400,\n        line_height: 18dp,\n        tracking: 0dp\n    );",
        "    --type-caption: elevation(\n        shadow: [],\n        surface: var(--color-bg-canvas)\n    );",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("root tag mismatch must fail"),
    );
    assert_eq!(error.stage(), Stage::Prepare, "{error}");
    assert_eq!(error.key(), Some("type.caption"), "{error}");
    assert_eq!(error.field_path(), None, "{error}");
    assert_eq!(error.expected_type(), Some("TextStyle"), "{error}");
    assert_eq!(
        error.raw_summary(),
        Some("elevation with 2 field(s)"),
        "{error}"
    );
    assert!(
        error
            .message()
            .contains("expected a `text-style` value, got typed value `elevation`"),
        "{error}"
    );

    // 10) 非语义命名空间里的引用目标缺失：引用扫描放行，TokenStore 判为合并阶段错误并带字段路径。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-canvas)\n    );",
        "        surface: var(--palette-missing-surface)\n    );",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("missing palette-namespace reference must fail at token prepare"),
    );
    assert_eq!(error.stage(), Stage::Merge, "{error}");
    assert_eq!(error.key(), Some("elevation.flat"), "{error}");
    assert_eq!(error.field_path(), Some("surface"), "{error}");
    assert_eq!(error.expected_type(), Some("Elevation"), "{error}");
    assert_eq!(
        error.raw_summary(),
        Some("elevation with 2 field(s)"),
        "{error}"
    );
    assert!(
        error
            .message()
            .contains("reference target `palette.missing.surface` is missing"),
        "{error}"
    );

    // 11) 字段自环：elevation.raised.surface 引用回 elevation.raised 本身，合并阶段环错误。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),",
        "        surface: var(--elevation-raised),",
    );
    let error = into_token(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("self-referencing field must be a cycle"),
    );
    assert_eq!(error.stage(), Stage::Merge, "{error}");
    assert_eq!(error.key(), Some("elevation.raised"), "{error}");
    assert_eq!(error.field_path(), Some("surface"), "{error}");
    assert!(
        error
            .message()
            .contains("reference cycle: elevation.raised -> elevation.raised"),
        "{error}"
    );

    // 12) 同源重复 key：在读取/合并源时失败，归为 ThemeError::Source，带源与行列位置。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--space-3: 9dp;");
    let error = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect_err("duplicate declaration must fail reading");
    match error {
        ThemeError::Source {
            source,
            message,
            position,
        } => {
            assert_eq!(source, "base");
            assert!(
                message.contains("duplicate token key `space.3`"),
                "{message}"
            );
            assert!(
                position
                    .as_deref()
                    .is_some_and(|at| at.starts_with("line ")),
                "{position:?}"
            );
        }
        other => panic!("expected Source error for same-source duplicate, got {other:?}"),
    }
}

/// §3.7 语义规则：六条规则在真实主题改写后各自报出 key/字段路径/规则分类；可选 border 与允许的语义色通过。
#[test]
fn semantic_rules_on_edited_real_themes_and_allowed_variants() {
    // 1) elevation-surface-pairing：raised 的 surface 改配 bg.surface。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),",
        "        surface: var(--color-bg-surface),",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("surface pairing must fail"),
    );
    assert_eq!(report.checked(), 24, "{report}");
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "surface");
    assert_eq!(issue.rule, SemanticRule::ElevationSurfacePairing);
    assert_eq!(issue.rule.name(), "elevation-surface-pairing");
    assert!(issue.detail.contains("color.bg.raised"), "{}", issue.detail);
    assert!(
        issue.detail.contains("color.bg.surface"),
        "{}",
        issue.detail
    );
    let display = report.to_string();
    assert!(display.contains("elevation-surface-pairing"), "{display}");
    assert!(display.contains("elevation.raised"), "{display}");
    assert!(display.contains("surface"), "{display}");

    // 2) elevation-border-role：border 引用 color.accent.default（不是 color.border.*）。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),\n        border: var(--color-border-subtle)",
        "        surface: var(--color-bg-raised),\n        border: var(--color-accent-default)",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("border role must be color.border.*"),
    );
    assert_eq!(report.checked(), 24, "{report}");
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "border");
    assert_eq!(issue.rule, SemanticRule::ElevationBorderRole);
    assert!(issue.detail.contains("color.border.*"), "{}", issue.detail);
    assert!(
        issue.detail.contains("color.accent.default"),
        "{}",
        issue.detail
    );

    // 3) shadow-color-role：阴影颜色引用 palette 别名（能转换成 Color，但不是登记的颜色角色）。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(
        &theme.base,
        "--palette-shadow: var(--color-shadow-contact);",
    );
    theme.base = edit_once(
        &theme.base,
        "spread: -2dp, color: var(--color-shadow-ambient))",
        "spread: -2dp, color: var(--palette-shadow))",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("shadow color must be a registered color role"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "shadow[1].color");
    assert_eq!(issue.rule, SemanticRule::ShadowColorRole);
    assert!(issue.detail.contains("palette.shadow"), "{}", issue.detail);
    assert!(issue.detail.contains("color.*"), "{}", issue.detail);

    // 4) flat-shadow-layers：给 flat 加一层阴影。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "    --elevation-flat: elevation(\n        shadow: [],",
        "    --elevation-flat: elevation(\n        shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact))],",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("flat must have zero shadow layers"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.flat");
    assert_eq!(issue.path, "shadow");
    assert_eq!(issue.rule, SemanticRule::FlatShadowLayers);
    assert!(issue.detail.contains("实际有 1 层"), "{}", issue.detail);

    // 5) minimum-shadow-layers：raised 只留一层阴影。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "            shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)),\n            shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient))",
        "            shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact))",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("non-flat needs at least two shadow layers"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "shadow");
    assert_eq!(issue.rule, SemanticRule::MinimumShadowLayers);
    assert!(issue.detail.contains("至少需要 2 层"), "{}", issue.detail);
    assert!(issue.detail.contains("实际有 1 层"), "{}", issue.detail);

    // 6) font-family-role：type.heading 引用 palette 字体栈（能转换为 FontStack 但不是 font.* 角色）。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--palette-stack: [\"Inter\", \"sans-serif\"];");
    theme.base = edit_once(
        &theme.base,
        "    --type-heading: text-style(\n        font_family: var(--font-ui),",
        "    --type-heading: text-style(\n        font_family: var(--palette-stack),",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("font_family must reference a font role"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "type.heading");
    assert_eq!(issue.path, "font_family");
    assert_eq!(issue.rule, SemanticRule::FontFamilyRole);
    assert!(issue.detail.contains("font.*"), "{}", issue.detail);
    assert!(issue.detail.contains("palette.stack"), "{}", issue.detail);

    // 7) 顶层别名被语义检查跟随：elevation.raised 别名到 elevation.overlay → surface 配对失败。
    let alias = ThemeSource::css_inline(
        "alias",
        "alias.css",
        ":root { --elevation-raised: var(--elevation-overlay); }",
    );
    let report = into_semantics(
        real_bundle()
            .with_shared_source(alias)
            .prepare(ThemeProfile::Light)
            .expect_err("aliased elevation must be checked against its level"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "surface");
    assert_eq!(issue.rule, SemanticRule::ElevationSurfacePairing);
    assert!(
        issue.detail.contains("color.bg.overlay"),
        "{}",
        issue.detail
    );

    // 允许的变化一：border 可选——raised 去掉 border，checked 少一条，prepare 成功。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),\n        border: var(--color-border-subtle)",
        "        surface: var(--color-bg-raised)",
    );
    let prepared = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect("border is optional for non-flat elevations");
    assert!(prepared.semantics_report().is_ok());
    assert_eq!(prepared.semantics_report().checked(), 23);

    // 允许的变化二：flat 可以带 border（规则不禁止），checked 多一条。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "    --elevation-flat: elevation(\n        shadow: [],\n        surface: var(--color-bg-canvas)\n    );",
        "    --elevation-flat: elevation(\n        shadow: [],\n        surface: var(--color-bg-canvas),\n        border: var(--color-border-subtle)\n    );",
    );
    let prepared = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect("flat may carry a border");
    assert!(prepared.semantics_report().is_ok());
    assert_eq!(prepared.semantics_report().checked(), 25);

    // 允许的变化三：阴影颜色引用已有的语义颜色角色（不是 color.shadow.*）也通过规则。
    let mut theme = RealTheme::load();
    theme.base = edit_once(
        &theme.base,
        "spread: -2dp, color: var(--color-shadow-ambient))",
        "spread: -2dp, color: var(--color-bg-canvas))",
    );
    let prepared = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect("existing semantic color roles are allowed as shadow color");
    assert!(prepared.semantics_report().is_ok());
    assert_eq!(prepared.semantics_report().checked(), 24);
    // 颜色确实来自被引用的语义角色（该 profile 的 bg.canvas）。
    let raised = prepared
        .snapshot()
        .get(gelv_token::Token::<gelv_token::Elevation>::new(
            "elevation.raised",
        ));
    let canvas = prepared
        .snapshot()
        .get(gelv_token::Token::<gelv_token::Color>::new(
            "color.bg.canvas",
        ));
    assert_eq!(raised.shadow[1].color, canvas);

    // 多条问题一次报出并按 (key, path, rule) 排序，Display 列出规则与路径。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--palette-stack: [\"Inter\", \"sans-serif\"];");
    theme.base = edit_once(
        &theme.base,
        "        surface: var(--color-bg-raised),\n        border: var(--color-border-subtle)",
        "        surface: var(--color-bg-surface),\n        border: var(--color-accent-default)",
    );
    theme.base = edit_once(
        &theme.base,
        "    --type-caption: text-style(\n        font_family: var(--font-ui),",
        "    --type-caption: text-style(\n        font_family: var(--palette-stack),",
    );
    let report = into_semantics(
        theme
            .bundle()
            .prepare(ThemeProfile::Light)
            .expect_err("three semantic violations must be reported together"),
    );
    assert_eq!(report.checked(), 24, "{report}");
    assert_eq!(report.issues().len(), 3, "{report}");
    let order: Vec<(&str, &str, SemanticRule)> = report
        .issues()
        .iter()
        .map(|issue| (issue.key, issue.path.as_str(), issue.rule))
        .collect();
    assert_eq!(
        order,
        vec![
            (
                "elevation.raised",
                "border",
                SemanticRule::ElevationBorderRole
            ),
            (
                "elevation.raised",
                "surface",
                SemanticRule::ElevationSurfacePairing
            ),
            ("type.caption", "font_family", SemanticRule::FontFamilyRole),
        ]
    );
    let display = report.to_string();
    assert!(
        display.starts_with("语义检查失败（评估 24 项规则，3 项问题）"),
        "{display}"
    );
    assert!(display.contains("elevation-border-role"), "{display}");
    assert!(display.contains("elevation-surface-pairing"), "{display}");
    assert!(display.contains("font-family-role"), "{display}");
    assert!(!report.is_ok());
    assert_eq!(report.len(), 3);
    assert!(!report.is_empty());
}

/// 源错误与缺失 profile：Source / MissingProfile 的字段与显示；prepare_all 不会在失败时给半套目录。
#[test]
fn source_and_missing_profile_errors_are_structured() {
    // 1) 真实主题目录不存在：base 源不可读 → Source。
    let missing_dir = repo_root().join("no-such-themes-dir-for-m2-accept");
    assert!(!missing_dir.exists());
    let error = ThemeBundle::from_theme_dir(&missing_dir, &css_adapter())
        .prepare(ThemeProfile::Light)
        .expect_err("missing theme dir must fail as Source");
    match error {
        ThemeError::Source {
            source,
            message,
            position,
        } => {
            assert_eq!(source, "base");
            assert!(message.contains("cannot read"), "{message}");
            assert_eq!(position, None, "unavailable source has no position");
        }
        other => panic!("expected Source error, got {other:?}"),
    }

    // 2) 未配置 profile：MissingProfile，而不是回退到别的 profile。
    let bundle = ThemeBundle::new(ThemeSource::css_file("base", themes_dir().join("base.css")))
        .with_profile(
            ThemeProfile::Light,
            ThemeSource::css_file("light", themes_dir().join("light.css")),
        );
    let error = bundle
        .prepare(ThemeProfile::Dark)
        .expect_err("a profile without a source must fail");
    assert_eq!(error, ThemeError::MissingProfile(ThemeProfile::Dark));
    assert_eq!(
        error.to_string(),
        "theme profile `dark` has no configured source"
    );

    // 3) base CSS 方言错误：Source 带 source/message/position（读取阶段先于角色检查）。
    let broken_base = ThemeSource::css_inline("base", "base.css", ":root { --space-0: ; }");
    let bundle = ThemeBundle::new(broken_base).with_profile(
        ThemeProfile::Light,
        ThemeSource::css_inline(
            "light",
            "light.css",
            read_file(themes_dir().join("light.css")),
        ),
    );
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("CSS syntax error must fail as Source");
    match error {
        ThemeError::Source {
            source,
            message,
            position,
        } => {
            assert_eq!(source, "base");
            assert!(message.contains("missing a value"), "{message}");
            assert_eq!(
                position.as_deref(),
                Some("line 1, column 20"),
                "{position:?}"
            );
        }
        other => panic!("expected Source error, got {other:?}"),
    }

    // 4) prepare_all：任一 profile 失败即整体失败，不返回部分目录。
    let mut theme = RealTheme::load();
    theme.light = edit_once(&theme.light, "  --color-bg-canvas: #f2f0eb;\n", "");
    let error = theme
        .bundle()
        .prepare_all()
        .expect_err("prepare_all must fail if one profile fails");
    match error {
        ThemeError::Roles(report) => {
            assert!(report.issues().iter().any(|issue| matches!(
                issue,
                RoleIssue::Missing {
                    profile: ThemeProfile::Light,
                    key: "color.bg.canvas",
                    ..
                }
            )));
        }
        other => panic!("expected Roles error from prepare_all, got {other:?}"),
    }
    // 错误可读：Display 与 Error::source 链都成立。
    let error: ThemeError = ThemeError::Roles(gelv_theme::RoleReport::default());
    assert!(error.to_string().contains("角色检查失败（0 项）"));
    assert!(std::error::Error::source(&error).is_some());
}
