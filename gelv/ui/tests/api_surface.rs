#![allow(
    clippy::doc_markdown,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! API 封口守卫：
//! 1. 导出清单快照：lib.rs 的公开模块与根重导出只允许清单里的名字（新增公开入口必须显式更新这里并评审）；
//! 2. 公共代码扫描：去掉注释与字符串后，公共文件里不得出现任何 GPUI/底座标识符；
//! 3. 公共签名扫描：不接受裸 token 值类型（Color/Length/...，只能出现在 Token<...> 里）；
//! 4. 样式面签名白名单：原语构造器（目前是 box_model.rs，后续 primitives/components 模块必须加入
//!    STYLE_SURFACE_FILES）只接受 token 句柄、闭集枚举、结构布尔与子 Box，拒绝数字、字符串与值类型；
//! 5. adapter / contract 两个私有模块不得对外公开。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn src_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// 读取公共源文件并统一成 LF：仓库在 Windows 上检出可能是 CRLF，而快照/门控断言按文本比较，
/// 不能让换行风格影响守卫结果（main 合并后实跑暴露：worktree 是 LF、主检出是 CRLF）。
fn read_public_file(name: &str) -> String {
    let path = src_dir().join(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("读取公共源文件 {name} 失败: {error}"));
    text.replace("\r\n", "\n")
}

/// 公共 API 所在的源文件清单；新增公开模块时必须把文件加进来。
const PUBLIC_FILES: [&str; 25] = [
    "lib.rs",
    "accessible_name.rs",
    "box_model.rs",
    "element.rs",
    "error.rs",
    "focus.rs",
    "geometry.rs",
    "host.rs",
    "icons.rs",
    "image.rs",
    "interaction.rs",
    "layout.rs",
    "metrics.rs",
    "motion.rs",
    "overlays.rs",
    "runtime.rs",
    "scroll.rs",
    "semantics.rs",
    "text_input.rs",
    "theme.rs",
    "time.rs",
    "tokens.rs",
    "typography.rs",
    "testing.rs",
    "virtual_list.rs",
];

/// 样式面文件：公开原语/组件的构造器只能接受 token 句柄与闭集语义参数。
const STYLE_SURFACE_FILES: [&str; 5] = [
    "box_model.rs",
    "interaction.rs",
    "layout.rs",
    "typography.rs",
    "text_input.rs",
];

/// 底座与底层绘制/语义桥 crate 的标识符（去掉注释/字符串后不得出现在公共文件里）。
///
/// 说明（lead 裁定，2026-12-27）：本地的 `Element<M>`（`src/element.rs`）是公开页面元素类型，
/// 裸 "Element" 从底座禁令中豁免，否则 `Element` 类型名会被误报；但 `ElementId`、`AnyElement`、
/// `IntoElement`、`Styled`、`Stateful` 等 GPUI 底座名字仍禁用，`gpui`/`gpui_platform` 仍禁用。
/// 不单列裸 "Window"——公共语义词汇里的 `Role::Window` 是 UIA/AccessKit 的窗口角色，不是 GPUI 的
/// `Window` 类型；真正的 GPUI 窗口类型只能经 `gpui`/`gpui_platform` 路径或私有 adapter 导入
/// （前者已禁，后者由导出快照与私有模块断言拦住）。`accesskit`/`accesskit_windows` 用于让语义
/// 模型与平台桥保持隔离（公共 API 不出现桥 crate 类型）。
const FORBIDDEN_BASE_IDENTIFIERS: [&str; 35] = [
    "gpui",
    "gpui_platform",
    "accesskit",
    "accesskit_windows",
    "WindowHandle",
    "AnyWindowHandle",
    "AsyncApp",
    "App",
    "Entity",
    "Context",
    "ElementId",
    "AnyElement",
    "IntoElement",
    "Styled",
    "Stateful",
    "Div",
    "Hsla",
    "Rgba",
    "Pixels",
    "Bounds",
    "FocusHandle",
    "MouseButton",
    "Keystroke",
    "PlatformInput",
    "QuitMode",
    "KeyBinding",
    "Render",
    "FontId",
    "Font",
    "FontFallbacks",
    "ClipboardItem",
    "Application",
    "EntityInputHandler",
    "div",
    "px",
];

/// 裸 token 值类型：只允许写成 Token<T> 的泛型实参，不得作为公共签名的参数/返回类型。
const FORBIDDEN_VALUE_TYPES: [&str; 10] = [
    "Color",
    "Length",
    "SignedLength",
    "Number",
    "Easing",
    "FontStack",
    "TextStyle",
    "Elevation",
    "ShadowLayer",
    "Hsla",
];

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn identifiers(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        } else {
            i += 1;
        }
    }
    out
}

/// 去掉注释与字符串/字符字面量，只保留代码（换行保留以维持行号）。
fn strip_non_code(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            out.push(' ');
            out.push(' ');
            i += 2;
            let mut depth = 1;
            while i < chars.len() && depth > 0 {
                if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else {
                    out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
        } else if c == 'r' && i + 1 < chars.len() && (chars[i + 1] == '"' || chars[i + 1] == '#') {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < chars.len() && chars[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < chars.len() && chars[j] == '"' {
                for _ in i..=j {
                    out.push(' ');
                }
                i = j + 1;
                while i < chars.len() {
                    if chars[i] == '"' {
                        let mut k = i + 1;
                        let mut got = 0;
                        while k < chars.len() && chars[k] == '#' && got < hashes {
                            got += 1;
                            k += 1;
                        }
                        if got == hashes {
                            for _ in i..k {
                                out.push(' ');
                            }
                            i = k;
                            break;
                        }
                    }
                    out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
                continue;
            }
            out.push(c);
            i += 1;
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                    continue;
                }
                let current = chars[i];
                out.push(if current == '\n' { '\n' } else { ' ' });
                i += 1;
                if current == '"' {
                    break;
                }
            }
        } else if c == '\'' {
            if i + 2 < chars.len() && chars[i + 2] == '\'' {
                for _ in i..i + 3 {
                    out.push(' ');
                }
                i += 3;
            } else if i + 1 < chars.len() && chars[i + 1] == '\\' {
                let mut j = i + 2;
                while j < chars.len() && chars[j] != '\'' {
                    j += 1;
                }
                let end = (j + 1).min(chars.len());
                for _ in i..end {
                    out.push(' ');
                }
                i = end;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// fn 关键字前是否是 pub（允许 pub const fn / pub async fn）。
fn is_public_fn(code: &str, fn_pos: usize) -> bool {
    let mut rest = code[..fn_pos].trim_end();
    loop {
        let stripped = ["const", "async"].into_iter().find_map(|qualifier| {
            rest.strip_suffix(qualifier).and_then(|before| {
                let before = before.trim_end();
                if before.len() < rest.len() - qualifier.len() && !before.ends_with(is_ident_char) {
                    Some(before)
                } else {
                    None
                }
            })
        });
        match stripped {
            Some(before) => rest = before,
            None => break,
        }
    }
    rest.ends_with("pub")
        && rest[..rest.len().saturating_sub(3)]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char(c))
}

/// 收集所有 fn 签名（含 trait 方法与私有函数）：返回 (是否 pub, 函数名, 签名剩余部分到花括号或分号)。
fn fn_signatures(code: &str) -> Vec<(bool, String, String)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < chars.len() {
        let boundary = (i == 0 || !is_ident_char(chars[i - 1]))
            && chars[i] == 'f'
            && chars[i + 1] == 'n'
            && !is_ident_char(chars[i + 2]);
        if boundary {
            let mut j = i + 2;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let name_start = j;
            while j < chars.len() && is_ident_char(chars[j]) {
                j += 1;
            }
            let name: String = chars[name_start..j].iter().collect();
            let mut k = j;
            let mut signature = String::new();
            while k < chars.len() && chars[k] != '{' && chars[k] != ';' {
                signature.push(chars[k]);
                k += 1;
            }
            let before: String = chars[..i].iter().collect();
            out.push((is_public_fn(&before, before.len()), name, signature));
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// 只保留签名里的类型文本：参数名剥离、self 参数跳过、返回类型保留。
fn signature_type_text(signature: &str) -> String {
    let chars: Vec<char> = signature.chars().collect();
    let Some(open) = chars.iter().position(|c| *c == '(') else {
        return signature.to_string();
    };
    let mut depth = 0usize;
    let mut close = None;
    for (index, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else {
        return signature.to_string();
    };
    let params: String = chars[open + 1..close].iter().collect();
    let mut types = String::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut parts = Vec::new();
    for c in params.chars() {
        match c {
            '(' | '<' | '[' => {
                depth += 1;
                current.push(c);
            }
            ')' | '>' | ']' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    parts.push(current);
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() || trimmed == "self" || trimmed == "mut self" {
            continue;
        }
        if let Some((_name, ty)) = trimmed.split_once(':') {
            types.push(' ');
            types.push_str(ty);
        } else {
            types.push(' ');
            types.push_str(trimmed);
        }
    }
    let rest: String = chars[close + 1..].iter().collect();
    if let Some((_, return_type)) = rest.split_once("->") {
        types.push(' ');
        types.push_str(return_type);
    }
    types
}

/// 从签名里去掉 Token<...> 泛型段，只留其余类型文本。
fn strip_token_generics(signature: &str) -> String {
    let chars: Vec<char> = signature.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let is_token = chars[i..].starts_with(&['T', 'o', 'k', 'e', 'n', '<']);
        if is_token {
            let mut depth = 1;
            i += 6;
            while i < chars.len() && depth > 0 {
                match chars[i] {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn export_list_matches_frozen_snapshot() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    let mut pub_modules: BTreeSet<String> = BTreeSet::new();
    let mut pub_uses: BTreeSet<String> = BTreeSet::new();
    for line in lib.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub mod ") {
            pub_modules.insert(rest.trim_end_matches(';').to_string());
        }
        if trimmed.starts_with("pub use ") && trimmed.ends_with(';') {
            pub_uses.insert(trimmed.to_string());
        }
    }
    let expected_modules: BTreeSet<String> = [
        "box_model",
        "element",
        "focus",
        "geometry",
        "icons",
        "image",
        "interaction",
        "layout",
        "metrics",
        "motion",
        "overlays",
        "runtime",
        "scroll",
        "semantics",
        "testing",
        "text_input",
        "theme",
        "time",
        "tokens",
        "typography",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(
        pub_modules, expected_modules,
        "公开模块清单变了：新增/删除公开模块必须同步更新导出快照并评审"
    );
    let expected_uses: BTreeSet<String> = [
        "pub use accessible_name::AccessibleName;",
        "pub use box_model::{Box, SizeRule};",
        "pub use element::Element;",
        "pub use error::UiError;",
        "pub use focus::{RovingActivation, RovingAxis, RovingFocus};",
        "pub use host::Host;",
        "pub use icons::{Icon, IconSize};",
        "pub use interaction::{FocusScope, InteractionState, Pressable};",
        "pub use layout::{Adaptive, CrossAxis, Frame, Grid, GridTrack, HStack, MainAxis};",
        "pub use layout::{SizeClass, Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, VStack};",
        "pub use metrics::UiScale;",
        "pub use motion::Activity;",
        "pub use motion::{CompletedTransition, DurationRole, EasingCurve, EasingRole, Interpolate};",
        "pub use motion::{ReducedMotion, StandardTransition, Track, TransitionRuntime};",
        "pub use motion::{TransitionStatus, TransitionTiming, TransitionTokens, TransitionView};",
        "pub use overlays::{DismissReason, Modal, OverlayAlign, OverlayPlacement, OverlaySide};",
        "pub use overlays::{Popup, ToastEndReason, ToastHost, ToastHostState};",
        "pub use overlays::{ToastId, ToastSpec, ToastTone, Tooltip};",
        "pub use runtime::{MessageSender, ViewHost};",
        "pub use scroll::ScrollArea;",
        "pub use text_input::{TextInput, TextInputState};",
        "pub use scroll::{ScrollAlign, ScrollAxis, ScrollBarVisibility, ScrollState};",
        "pub use scroll::{VirtualItemHeight, VirtualListState};",
        "pub use virtual_list::VirtualList;",
        "pub use semantics::SemanticId;",
        "pub use theme::Theme;",
        "pub use time::{Clock, ManualClock, SystemClock};",
        "pub use typography::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap};",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(
        pub_uses, expected_uses,
        "根重导出清单变了：新增/删除公开名字必须同步更新导出快照并评审"
    );
    // testing 模块只能由 test-support 特性开启。
    let raw_lib = read_public_file("lib.rs");
    assert!(
        raw_lib.contains("#[cfg(feature = \"test-support\")]\npub mod testing;"),
        "testing 模块必须由 test-support 特性门控"
    );
    // adapter 与 contract 只能私有。
    assert!(lib.contains("mod adapter;"), "adapter 必须以私有模块声明");
    assert!(lib.contains("mod contract;"), "contract 必须以私有模块声明");
    for forbidden in [
        "pub mod adapter",
        "pub mod contract",
        "pub use adapter",
        "pub use contract",
    ] {
        assert!(
            !lib.contains(forbidden),
            "底座适配层不得公开：发现 [{forbidden}]"
        );
    }
}

#[test]
fn public_code_never_mentions_backend_types_or_draw_entrypoints() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_BASE_IDENTIFIERS.into_iter().collect();
    let mut violations = Vec::new();
    for file in PUBLIC_FILES {
        let code = strip_non_code(&read_public_file(file));
        for identifier in identifiers(&code) {
            if forbidden.contains(identifier.as_str()) {
                violations.push(format!("{file}: [{identifier}]"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "公共代码里出现了底座/绘制标识符（页面可导入的名字里不得有 GPUI 类型或绘制入口）:\n{}",
        violations.join("\n")
    );
}

#[test]
fn public_signatures_never_expose_bare_token_value_types() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_VALUE_TYPES.into_iter().collect();
    let mut violations = Vec::new();
    for file in PUBLIC_FILES {
        let code = strip_non_code(&read_public_file(file));
        for (_, name, signature) in fn_signatures(&code) {
            let stripped = strip_token_generics(&signature_type_text(&signature));
            for identifier in identifiers(&stripped) {
                if forbidden.contains(identifier.as_str()) {
                    violations.push(format!("{file}: fn {name} 暴露了裸值类型 [{identifier}]"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "公共签名只能按 Token<...> 接受值类型，不得直接暴露裸 Color/Length 等:\n{}",
        violations.join("\n")
    );
}

#[test]
fn style_surface_builders_only_accept_token_handles_and_closed_types() {
    // 样式面签名里去掉 Token<...> 后，只允许出现这些标识符（外加函数名本身）。
    // 排版模块（typography.rs）公开的是平台无关算法与 Text 构建器：它的签名除了 token 句柄与闭集语义类型
    // （TextRole / TextTone / TextAlign / TextWrap / TextOverflow、字体目录/覆盖/运行计划值、Shaper/MeasureShaper/
    // TextMeasure/LeafMeasure 测量扩展点）
    // 之外，还合法地使用文本内容（&str）、几何/计数/布尔（f64、usize、bool、u8、u16、u32、char）、
    // 容器与标准接口（Vec、Option、Result、String、Into、AsRef、Path、dyn）。
    // 裸 Color/Length/FontStack/TextStyle 等值类型仍被上面的全局签名检查与下面的 Text 构建器守卫拒绝。
    let allowed: BTreeSet<&str> = [
        "self",
        "mut",
        "Box",
        "SizeRule",
        "bool",
        "impl",
        "IntoIterator",
        "Item",
        "where",
        "Sized",
        "Clone",
        // 排版模块（typography.rs）的合法词表。
        "str",
        "Text",
        "TextRole",
        "TextTone",
        "TextAlign",
        "TextWrap",
        "TextOverflow",
        "MeasureShaper",
        "TextCluster",
        "ResolvedTextStyle",
        "TextLayoutRequest",
        "TextLayout",
        "TextRunPlan",
        "PlannedRun",
        "LaidOutRun",
        "LineBox",
        "RunKind",
        "TypographyDiagnostic",
        "TypographyError",
        "Shaper",
        "ShapeRequest",
        "ShapeResult",
        "FontCatalog",
        "FontCatalogBuilder",
        "FontFace",
        "FontCoverage",
        "FontSource",
        "Theme",
        "Vec",
        "Option",
        "Result",
        "String",
        "Into",
        "AsRef",
        "Path",
        "dyn",
        "f64",
        "u8",
        "u16",
        "u32",
        "char",
        "usize",
        // Box 核心新增的闭集/协议值对象（只放类型名，不放 f64/f32/String：样式入口仍拒绝裸数字与裸字符串）。
        "Margin",
        "FillWeight",
        "Arc",
        "LeafMeasure",
        "Constraints",
        "MeasureResult",
        "Size",
        "LaidOutBox",
        "Point",
        "Activity",
        // 布局原语（layout.rs）的合法词表：子元素/消息泛型、共享闭集与 AccessibleName。
        "Element",
        "M",
        "MainAxis",
        "CrossAxis",
        "GridTrack",
        "SizeClass",
        "SplitDirection",
        "SplitState",
        "SplitRatio",
        "AccessibleName",
        "f32",
        // 交互原语（interaction.rs）：token 句柄（Token<Length> 经 strip 掉）、闭集角色/状态/语义 id、
        // 内容闭包与激活回调；不含裸数字/裸字符串/裸颜色。
        "InteractionState",
        "ToggleState",
        "Role",
        "SemanticId",
        // 集合位置与数值/范围值（semantics.rs 的闭集语义类型）：Pressable/FocusScope 的
        // `.collection()`/`.range()` 语义附着入口接受它们；它们不是样式值（颜色/长度/字号/间距），
        // 仍由全局裸 token 值类型守卫与样式面守卫拒绝真正的裸样式。
        "Collection",
        "RangeValue",
        "Live",
        "RovingFocus",
        "Fn",
        "static",
        // 文本输入接线（text_input.rs）的原语/句柄与内核类型：公开构造器只接受语义角色/tone、占位文本、
        // 结构布尔、无载荷消息、共享句柄与语义 id；内核方法接受纯数据命令/选区/组合值与注入的 Duration，
        // 不含裸样式（颜色/字号/间距/字体）。
        "TextInput",
        "TextInputState",
        "TextInputModel",
        "EditCommand",
        "EditOutcome",
        "Composition",
        "Selection",
        "Duration",
        "Range",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut violations = Vec::new();
    for file in STYLE_SURFACE_FILES {
        let code = strip_non_code(&read_public_file(file));
        for (is_public, name, signature) in fn_signatures(&code) {
            if !is_public {
                continue;
            }
            let stripped = strip_token_generics(&signature_type_text(&signature));
            for identifier in identifiers(&stripped) {
                if identifier == name || keywords.contains(identifier.as_str()) {
                    continue;
                }
                if !allowed.contains(identifier.as_str()) {
                    violations.push(format!(
                        "{file}: fn {name} 的参数/返回类型里出现了非白名单标识符 [{identifier}]（裸样式入口？）"
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "原语构造器只能接受 token 句柄、闭集枚举、结构布尔与子 Box（传裸颜色/裸 padding/裸圆角必须不能编译）:\n{}",
        violations.join("\n")
    );
}

/// Text 原语只暴露语义构造器与五个可调项：方法名与参数类型都必须是闭集语义类型。
#[test]
fn text_builder_exposes_only_semantic_controls() {
    let code = strip_non_code(&read_public_file("typography.rs"));
    let start = code
        .find("impl Text {")
        .expect("typography.rs 应有 impl Text 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "heading",
        "title",
        "body",
        "bodystrong",
        "label",
        "caption",
        "code",
        "tone",
        "align",
        "wrap",
        "max_lines",
        "overflow",
        "content",
        "role",
        "request",
        "plan",
        "layout",
    ]
    .into_iter()
    .collect();
    let mut public_names = BTreeSet::new();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "Text",
        "TextRole",
        "TextTone",
        "TextAlign",
        "TextWrap",
        "TextOverflow",
        "impl",
        "Into",
        "String",
        "usize",
        "str",
        "TextLayoutRequest",
        "Option",
        "f64",
        "FontCatalog",
        "Theme",
        "TextRunPlan",
        "Shaper",
        "dyn",
        "Result",
        "TextLayout",
        "TypographyError",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!("Text::{name} 不是语义构造器/可调项/测量方法"));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "Text::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Text 构建器只应暴露语义控件（不允许裸字体/字号/字重/行高/字距/颜色入口）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "Text 的公开方法集合必须恰好是语义构造器、五个可调项与测量/访问方法"
    );
}

/// ScrollArea 原语只暴露契约 §5.3 的六个构造器/可调项：方法名与参数/返回类型都必须是闭集语义类型
/// （滚动句柄、轴/滚动条闭集枚举、SizeRule、消息 M 与内容子元素 `impl Into<Element<M>>`），
/// 不接受裸颜色/裸尺寸/GPUI 类型/trait object。`pub(crate)` 的 `into_node` 不算公开方法。
#[test]
fn scroll_area_builder_exposes_only_contract_controls() {
    let code = strip_non_code(&read_public_file("scroll.rs"));
    let start = code
        .find("impl<M: Clone + 'static> ScrollArea<M> {")
        .expect("scroll.rs 应有 ScrollArea 的 impl 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "new",
        "axis",
        "scrollbar",
        "width",
        "height",
        "on_scroll",
        "child",
    ]
    .into_iter()
    .collect();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "ScrollState",
        "ScrollAxis",
        "ScrollBarVisibility",
        "SizeRule",
        "M",
        "impl",
        "Into",
        "Element",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut public_names = BTreeSet::new();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!("ScrollArea::{name} 不是契约 §5.3 的构造器/可调项"));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "ScrollArea::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "ScrollArea 只应暴露契约 §5.3 的闭集控件（不接受裸颜色/裸尺寸/GPUI 类型/trait object）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "ScrollArea 的公开方法集合必须恰好是 new/axis/scrollbar/width/height/on_scroll/child"
    );
}

/// ImageView 低层公开图像原语只暴露 contract §5.1 Image 的一对一构造器/可调项：方法名与参数/返回类型
/// 必须是闭集语义类型（ImageSource、AccessibleName、ImageFit、Token<Length> 经 strip、SizeRule、消息 M、
/// `impl Into<AccessibleName>`），不接受裸颜色/裸尺寸/裸字符串宽度/GPUI 类型；新方法必须同步更新本守卫。
#[test]
fn image_view_builder_exposes_only_contract_controls() {
    let code = strip_non_code(&read_public_file("image.rs"));
    let start = code
        .find("impl<M: Clone + 'static> ImageView<M> {")
        .expect("image.rs 应有 ImageView 的 impl 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "new",
        "decorative",
        "fit",
        "radius",
        "width",
        "height",
        "on_load",
        "on_error",
    ]
    .into_iter()
    .collect();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "ImageView",
        "M",
        "ImageSource",
        "AccessibleName",
        "impl",
        "Into",
        "ImageFit",
        "SizeRule",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut public_names = BTreeSet::new();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!(
                "ImageView::{name} 不是契约 §5.1 Image 的一对一入口"
            ));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "ImageView::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "ImageView 只应暴露闭集语义控件（不接受裸颜色/裸尺寸/裸字符串宽度/GPUI 类型）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "ImageView 的公开方法集合必须恰好是 new/decorative/fit/radius/width/height/on_load/on_error"
    );
    // 公开低层原语必须可转成 Element<M>（M5 Image 组件包装依赖 From/Into）。
    assert!(
        code.contains("impl<M: Clone + 'static> From<ImageView<M>> for Element<M>"),
        "ImageView 必须提供 From<ImageView<M>> for Element<M>"
    );
}

/// `ScrollNode` 与运行协议（`scroll_wiring`）保持 crate 私有：公开面只有 `ScrollArea`；滚动条绘制与
/// GPUI 事件接入由后续运行时任务消费 crate 内协议。
#[test]
fn scroll_node_protocol_and_wiring_stay_crate_private() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod scroll_wiring;"),
        "scroll_wiring 应以私有模块声明"
    );
    for forbidden in [
        "pub mod scroll_wiring",
        "pub use scroll_wiring",
        "pub use crate::scroll_wiring",
    ] {
        assert!(
            !lib.contains(forbidden),
            "运行协议不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        !PUBLIC_FILES.contains(&"scroll_wiring.rs"),
        "scroll_wiring.rs 保持 crate 私有，不列入公共源文件清单"
    );

    let code = strip_non_code(&read_public_file("scroll.rs"));
    assert!(
        code.contains("pub struct ScrollArea<M: Clone + 'static> {"),
        "ScrollArea 应是 scroll.rs 的公开项"
    );
    assert!(
        code.contains("pub(crate) struct ScrollNode<M: Clone + 'static>"),
        "ScrollNode 应存在且保持 crate 私有"
    );
    assert!(!code.contains("pub struct ScrollNode"));
    for accessor in [
        "pub(crate) fn state(&self)",
        "pub(crate) fn axis(&self)",
        "pub(crate) fn scrollbar(&self)",
        "pub(crate) fn width(&self)",
        "pub(crate) fn height(&self)",
        "pub(crate) fn on_scroll(&self)",
        "pub(crate) fn content(&self)",
        "pub(crate) fn into_node(self)",
        "pub(crate) fn as_scroll(&self)",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    for leaked in ["pub fn into_node", "pub fn as_scroll"] {
        assert!(
            !code.contains(leaked),
            "ScrollNode 访问器不得公开：发现 [{leaked}]"
        );
    }
}

#[test]
fn private_internal_modules_are_the_only_place_with_backend_code() {
    // 反向确认：adapter 目录确实使用了 gpui（它不是空壳），而公共文件一个都没有。
    let adapter_files: Vec<String> = fs::read_dir(src_dir().join("adapter"))
        .expect("adapter 目录存在")
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(adapter_files.iter().any(|name| name == "app.rs"));
    assert!(adapter_files.iter().any(|name| name == "paint.rs"));
    assert!(adapter_files.iter().any(|name| name == "fonts.rs"));
    let adapter_code = read_public_file("adapter/app.rs") + &read_public_file("adapter/paint.rs");
    assert!(
        adapter_code.contains("gpui"),
        "adapter 模块应是对 GPUI 的真实封装"
    );
}

#[test]
fn element_is_exempt_from_backend_identifier_ban_but_gpui_types_stay_forbidden() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_BASE_IDENTIFIERS.into_iter().collect();
    assert!(
        !forbidden.contains("Element"),
        "本地的 Element<M> 按 lead 裁定豁免裸标识符检查"
    );
    for kept in [
        "gpui",
        "gpui_platform",
        "ElementId",
        "AnyElement",
        "IntoElement",
        "Styled",
        "Stateful",
        "AnyWindowHandle",
        "FocusHandle",
    ] {
        assert!(
            forbidden.contains(kept),
            "底座标识符 [{kept}] 必须保留在禁令里"
        );
    }
    // 在本地的 Element 类型与调用形状上扫描：不应命中底座禁令。
    let allowed = strip_non_code(
        "pub struct Element<M: Clone + 'static> { node: u8 } pub fn view() -> Element<Msg> { Element::diagnostic(\"x\") }",
    );
    let local_hits: Vec<String> = identifiers(&allowed)
        .into_iter()
        .filter(|identifier| forbidden.contains(identifier.as_str()))
        .collect();
    assert!(
        local_hits.is_empty(),
        "本地 Element 的合法用法不应被禁：{local_hits:?}"
    );
    // 合成一段泄漏 GPUI 类型/绘制入口的公共代码：扫描必须仍能命中它们。
    let leaked = strip_non_code(
        "pub fn leak(window: &gpui::Window, element: &mut IntoElement) -> ElementId { let _ = Styled::id; ElementId::new() }",
    );
    let leaked_hits: BTreeSet<String> = identifiers(&leaked)
        .into_iter()
        .filter(|identifier| forbidden.contains(identifier.as_str()))
        .collect();
    let expected: BTreeSet<String> = ["ElementId", "IntoElement", "Styled", "gpui"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        leaked_hits, expected,
        "gpui/IntoElement/Styled/ElementId 等底座名字必须仍被扫描命中"
    );
}

#[test]
fn element_module_exports_only_element_and_keeps_node_protocol_crate_private() {
    let code = strip_non_code(&read_public_file("element.rs"));
    let top_level_pub: Vec<&str> = code
        .lines()
        .filter(|line| line.starts_with("pub "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        ["pub struct Element<M: Clone + 'static> {"],
        "element.rs 的公开项只允许是 Element"
    );
    for needle in [
        "pub trait ",
        "pub enum ",
        "pub type ",
        "pub const ",
        "pub static ",
        "pub mod ",
        "pub use ",
    ] {
        assert!(!code.contains(needle), "element.rs 不应出现 [{needle}]");
    }
    assert!(
        code.contains("pub(crate) trait ElementNode<M: Clone + 'static>: 'static"),
        "节点协议 ElementNode 应存在且保持 crate 私有"
    );
    for internal in [
        "struct BoxNode {",
        "struct TextNode {",
        "struct DiagnosticNode {",
    ] {
        assert!(code.contains(internal), "缺少内部节点 {internal}");
    }
    for accessor in [
        "pub(crate) fn node(&self)",
        "pub(crate) fn as_box(&self)",
        "pub(crate) fn as_text(&self)",
        "pub(crate) fn from_node<N>",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    assert!(!code.contains("pub fn from_node"));
    assert!(!code.contains("pub fn as_box"));
    assert!(!code.contains("pub fn as_text"));
    assert!(!code.contains("pub trait ElementNode"));
}

#[test]
fn interaction_module_exposes_only_primitives_and_keeps_nodes_crate_private() {
    let code = strip_non_code(&read_public_file("interaction.rs"));
    let top_level_pub: Vec<&str> = code
        .lines()
        .filter(|line| line.starts_with("pub "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        [
            "pub struct InteractionState {",
            "pub struct Pressable<M: Clone + 'static> {",
            "pub struct FocusScope<M: Clone + 'static> {",
        ],
        "interaction.rs 的公开项只允许是 InteractionState/Pressable/FocusScope（节点类型保持 crate 私有）"
    );
    for needle in [
        "pub trait ",
        "pub enum ",
        "pub type ",
        "pub const ",
        "pub static ",
        "pub mod ",
        "pub use ",
    ] {
        assert!(!code.contains(needle), "interaction.rs 不应出现 [{needle}]");
    }
    for internal in [
        "struct SemanticWrapperNode<M: Clone + 'static> {",
        "pub(crate) struct PressableNode<M: Clone + 'static> {",
        "pub(crate) struct FocusScopeNode<M: Clone + 'static> {",
        "pub(crate) struct SemanticAttrs {",
        "pub(crate) struct InteractiveSemantics {",
        "pub(crate) struct ScopeSemantics {",
    ] {
        assert!(code.contains(internal), "缺少内部类型 {internal}");
    }
    for accessor in [
        "pub(crate) fn semantic_attrs_of<M: Clone + 'static>",
        "pub(crate) fn focus_role_for(role: Role)",
        "pub(crate) fn interaction_state_from_layer(",
        "pub(crate) fn state_weights(state: &InteractionState)",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    for forbidden in [
        "pub fn semantic_attrs_of",
        "pub fn focus_role_for",
        "pub fn interaction_state_from_layer",
        "pub fn state_weights",
        "pub struct PressableNode",
        "pub struct FocusScopeNode",
        "pub struct SemanticWrapperNode",
        "pub struct SemanticAttrs",
        "pub struct InteractiveSemantics",
        "pub struct ScopeSemantics",
    ] {
        assert!(
            !code.contains(forbidden),
            "interaction.rs 不应公开 [{forbidden}]"
        );
    }
    // Element 语义附着方法、Pressable/FocusScope 到 Element 的转换都在本模块；根重导出由导出快照守卫覆盖。
    assert!(
        code.contains("impl<M: Clone + 'static> Element<M> {"),
        "应提供 Element 语义附着方法"
    );
    assert!(code.contains("impl<M: Clone + 'static> From<Pressable<M>> for Element<M>"));
    assert!(code.contains("impl<M: Clone + 'static> From<FocusScope<M>> for Element<M>"));
}

#[test]
fn overlays_module_keeps_nodes_private_and_public_surface_frozen() {
    // overlays.rs 的公开项清单是冻结面：新增/删除公开名字必须评审并同步 lib.rs 导出、README 与编译样例。
    // 浮层节点类型（PopupNode/ModalNode/TooltipNode/ToastHostNode）保持 pub(crate)，运行时在 crate 内
    // 通过 Element::node().as_any().downcast_ref 分派，页面不能命名或构造它们。
    let code = strip_non_code(&read_public_file("overlays.rs"));
    let expected: BTreeSet<&str> = [
        "DismissReason",
        "OverlaySide",
        "OverlayAlign",
        "OverlayPlacement",
        "OverlayInsets",
        "PositionRequest",
        "PositionResult",
        "place_overlay",
        "OverlayLayer",
        "LayerValues",
        "OverlayKey",
        "OverlayState",
        "OpenTrigger",
        "OverlayFocusPolicy",
        "OverlayOptions",
        "DismissIntent",
        "OverlayInfo",
        "OverlayHost",
        "TOOLTIP_SHOW_DELAY",
        "TooltipPhase",
        "TooltipState",
        "TOAST_MAX_VISIBLE",
        "TOAST_WAITING_CAPACITY",
        "TOAST_MAX_DEFERRED",
        "TOAST_CLOSE_LABEL",
        "ToastEndReason",
        "ToastId",
        "ToastTone",
        "ToastAction",
        "ToastSpec",
        "IntoToastSpec",
        "ToastHostState",
        "ToastHostConfig",
        "ToastStatus",
        "ToastInfo",
        "ToastHostEvent",
        "ToastHostModel",
        "Popup",
        "Modal",
        "Tooltip",
        "ToastHost",
    ]
    .into_iter()
    .collect();
    let mut found: BTreeSet<String> = BTreeSet::new();
    for line in code.lines().filter(|line| line.starts_with("pub ")) {
        let mut parts = line.split_whitespace();
        let _pub_keyword = parts.next();
        let _kind = parts.next();
        if let Some(rest) = parts.next() {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            found.insert(name);
        }
    }
    let expected_owned: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        found, expected_owned,
        "overlays.rs 的公开项清单变了：新增/删除公开名字必须同步 api_surface 与 README 并评审"
    );
    for internal in [
        "pub(crate) struct PopupNode",
        "pub(crate) struct ModalNode",
        "pub(crate) struct TooltipNode",
        "pub(crate) struct ToastHostNode",
    ] {
        assert!(code.contains(internal), "缺少 crate 私有节点：{internal}");
    }
    for forbidden in [
        "pub struct PopupNode",
        "pub struct ModalNode",
        "pub struct TooltipNode",
        "pub struct ToastHostNode",
        "pub fn from_node",
        "pub fn node(&self)",
        "pub fn as_any",
        "pub trait ElementNode",
    ] {
        assert!(
            !code.contains(forbidden),
            "浮层节点协议不得公开：{forbidden}"
        );
    }
}

#[test]
fn color_value_layer_stays_crate_private() {
    // 颜色值、source-over 合成与 WCAG 辅助只服务 crate 内部绘制/状态层/测试；
    // 页面与公共样式面仍只能传 Token<Color>，不得导出裸颜色或混合结果。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod color;"),
        "颜色值模块应以私有模块声明：mod color;"
    );
    for forbidden in ["pub mod color", "pub use color", "pub use crate::color"] {
        assert!(
            !lib.contains(forbidden),
            "颜色值层不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        src_dir().join("color.rs").exists(),
        "src/color.rs 应存在并保持私有"
    );
    assert!(
        !PUBLIC_FILES.contains(&"color.rs"),
        "color.rs 保持 crate 私有，不列入公共源文件清单"
    );
}

#[test]
fn elevation_layer_stays_crate_private() {
    // 阴影解析、配对与换算只服务 crate 内部绘制；页面只能传 Token<Elevation> 选语义等级，
    // 不得导入 elevation 模块或接触裸阴影/模糊/偏移。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod elevation;"),
        "抬升解析模块应以私有模块声明：mod elevation;"
    );
    for forbidden in [
        "pub mod elevation",
        "pub use elevation",
        "pub use crate::elevation",
    ] {
        assert!(
            !lib.contains(forbidden),
            "抬升解析层不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        src_dir().join("elevation.rs").exists(),
        "src/elevation.rs 应存在并保持私有"
    );
    assert!(
        !PUBLIC_FILES.contains(&"elevation.rs"),
        "elevation.rs 保持 crate 私有，不列入公共源文件清单"
    );
    // 解析层不接触 GPUI，GPUI 阴影类型只出现在私有 adapter 里。
    let elevation_code = strip_non_code(&read_public_file("elevation.rs"));
    assert!(
        !identifiers(&elevation_code)
            .iter()
            .any(|name| name == "gpui"),
        "elevation.rs 不应出现 gpui 标识符"
    );
}

#[test]
fn state_layer_stays_crate_private() {
    // 交互状态机、状态层合成与过渡权重只服务 crate 内消费者（Box / 组件 / 焦点与指针接线）；
    // 页面不直接持有状态机或裸颜色，state 模块不公开、不进入 PUBLIC_FILES。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod state;"),
        "状态层模块应以私有模块声明：mod state;"
    );
    for forbidden in ["pub mod state", "pub use state", "pub use crate::state"] {
        assert!(
            !lib.contains(forbidden),
            "状态层不得公开：发现 [{forbidden}]"
        );
    }
    let state_path = src_dir().join("state.rs");
    assert!(state_path.exists(), "src/state.rs 应存在并保持私有");
    assert!(
        !PUBLIC_FILES.contains(&"state.rs"),
        "state.rs 保持 crate 私有，不列入公共源文件清单"
    );
    // 状态层不接触底座：私有源文件里也不得出现 GPUI 标识符（平台能力只能经 adapter）。
    let state = strip_non_code(
        &fs::read_to_string(&state_path)
            .expect("读取 state.rs 失败")
            .replace("\r\n", "\n"),
    );
    for identifier in ["gpui", "gpui_platform", "Hsla", "Rgba", "Pixels", "Window"] {
        assert!(
            !identifiers(&state).iter().any(|found| found == identifier),
            "状态层不得依赖底座标识符 [{identifier}]（平台能力由 adapter/焦点/绘制消费者负责）"
        );
    }
}

#[test]
fn layout_module_is_public_and_accessible_name_module_stays_private() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("pub mod layout;"),
        "布局模块必须以 pub mod layout; 公开"
    );
    assert!(
        lib.contains("mod accessible_name;"),
        "accessible_name 模块必须私有声明"
    );
    assert!(
        lib.contains("pub use accessible_name::AccessibleName;"),
        "AccessibleName 必须从 crate 根重导出"
    );
    assert!(
        !lib.contains("pub mod accessible_name"),
        "accessible_name 模块不得公开：pub mod accessible_name 必须不存在"
    );
    assert!(
        !lib.contains("pub use accessible_name::{"),
        "AccessibleName 只允许单向重导出，不公开模块内其他名字"
    );
    let layout_path = src_dir().join("layout.rs");
    let accessible_path = src_dir().join("accessible_name.rs");
    assert!(layout_path.exists(), "src/layout.rs 应存在");
    assert!(accessible_path.exists(), "src/accessible_name.rs 应存在");
    assert!(PUBLIC_FILES.contains(&"layout.rs"));
    assert!(PUBLIC_FILES.contains(&"accessible_name.rs"));
    assert!(STYLE_SURFACE_FILES.contains(&"layout.rs"));
    assert!(
        !STYLE_SURFACE_FILES.contains(&"accessible_name.rs"),
        "AccessibleName 不是样式面，不列入 STYLE_SURFACE_FILES"
    );

    // 布局的 lowering / 文本叶工厂 / SplitPane 交互钩子保持 crate 私有，不进入页面可见的公共名字。
    let layout = strip_non_code(&read_public_file("layout.rs"));
    for internal in [
        "pub(crate) fn lower_element",
        "pub(crate) fn typography_text_factory",
        "pub(crate) type TextLeafFactory",
        "pub(crate) struct SplitGeometry",
        "pub(crate) enum SplitKey",
    ] {
        assert!(
            layout.contains(internal),
            "缺少 crate 内布局接点 {internal}"
        );
    }
    for forbidden in [
        "pub fn lower_element",
        "pub fn typography_text_factory",
        "pub trait TextMeasure",
        "pub struct TextMeasure",
        "pub fn select_size_class",
        "pub fn apply_drag",
    ] {
        assert!(
            !layout.contains(forbidden),
            "布局 crate 内接点不得公开：发现 [{forbidden}]"
        );
    }

    // AccessibleName 模块的公开项只有 AccessibleName 类型（字段私有）；方法在 impl 内。
    let accessible = strip_non_code(&read_public_file("accessible_name.rs"));
    let top_level_pub: Vec<&str> = accessible
        .lines()
        .filter(|line| line.starts_with("pub "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        ["pub struct AccessibleName(String);"],
        "accessible_name.rs 的公开项只允许是 AccessibleName"
    );
    assert!(
        accessible.contains("pub fn new(text: impl Into<String>) -> Result<Self, UiError>"),
        "AccessibleName::new(impl Into<String>) -> Result<Self, UiError> 是冻结签名"
    );
    assert!(accessible.contains("pub fn as_str(&self) -> &str"));
    assert!(accessible.contains("#[track_caller]"));
    let accessible_raw = read_public_file("accessible_name.rs");
    assert!(
        accessible_raw.contains("可访问名称不能为空或仅空白"),
        "AccessibleName 的错误消息必须与契约原文一致"
    );
}

#[test]
fn text_input_builder_exposes_only_semantic_controls() {
    let code = strip_non_code(&read_public_file("text_input.rs"));
    let start = code
        .find("impl<M: Clone + 'static> TextInput<M> {")
        .expect("text_input.rs 应有 impl<M: Clone + 'static> TextInput<M> 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    // semantic_id/labelled_by/described_by/error_message 写入节点 SemanticAttrs（SemanticId 由 semantics 提供）；
    // 本守卫强制它们只接受 impl Into<SemanticId>，不接受裸样式入口。
    let expected: BTreeSet<&str> = [
        "new",
        "text_role",
        "tone",
        "placeholder",
        "disabled",
        "read_only",
        "invalid",
        "required",
        "name",
        "min_rows",
        "max_rows",
        "on_change",
        "on_submit",
        "on_focus",
        "on_blur",
        "semantic_id",
        "labelled_by",
        "described_by",
        "error_message",
    ]
    .into_iter()
    .collect();
    let mut public_names = BTreeSet::new();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "TextInput",
        "M",
        "TextInputState",
        "TextRole",
        "TextTone",
        "impl",
        "Into",
        "String",
        "bool",
        "u8",
        "SemanticId",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!(
                "TextInput::{name} 不是冻结契约里的语义构造器/可调项/回调"
            ));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "TextInput::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "TextInput 只应暴露语义角色/tone、占位文本、结构布尔、无载荷消息、共享句柄与语义 id（不允许裸颜色/字号/字体/间距入口）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "TextInput 的公开方法集合必须恰好是冻结契约的构造器、可调项与回调方法"
    );
}

#[test]
fn text_input_wiring_stays_crate_private() {
    // 键/IME/指针/几何/语义的纯接线只服务 crate 内运行时与适配层；页面只看到 TextInputState 与 TextInput。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod text_input_wiring;"),
        "接线模块应以私有模块声明：mod text_input_wiring;"
    );
    for forbidden in [
        "pub mod text_input_wiring",
        "pub use text_input_wiring",
        "pub use crate::text_input_wiring",
    ] {
        assert!(
            !lib.contains(forbidden),
            "文本输入接线模块不得公开：发现 [{forbidden}]"
        );
    }
    let path = src_dir().join("text_input_wiring.rs");
    assert!(path.exists(), "src/text_input_wiring.rs 应存在并保持私有");
    assert!(
        !PUBLIC_FILES.contains(&"text_input_wiring.rs"),
        "text_input_wiring.rs 保持 crate 私有，不列入公共源文件清单"
    );
    let wiring = strip_non_code(
        &fs::read_to_string(&path)
            .expect("读取 text_input_wiring.rs 失败")
            .replace("\r\n", "\n"),
    );
    for identifier in ["gpui", "gpui_platform", "Hsla", "Rgba", "Pixels", "Window"] {
        assert!(
            !identifiers(&wiring).iter().any(|found| found == identifier),
            "文本输入接线不得依赖底座标识符 [{identifier}]（平台能力由 adapter/运行时负责）"
        );
    }
}

/// 图标管线守卫：公开面只含闭集图标/尺寸/只读几何；几何表在构建期从资产生成，不检入 src；
/// 绘制入口（GPUI PathBuilder/paint_path）保持在私有 adapter，不预栅格化、不进入公共签名。
#[test]
fn icons_module_is_public_and_generation_stays_build_time() {
    assert!(
        PUBLIC_FILES.contains(&"icons.rs"),
        "icons.rs 是公开模块，必须登记进公共文件清单"
    );
    let icons = read_public_file("icons.rs");
    let icons_code = strip_non_code(&icons);
    assert!(
        icons.contains("include!(concat!(env!(\"OUT_DIR\"), \"/icon_table.rs\"))"),
        "图标几何表必须由构建期生成到 OUT_DIR 并被 icons.rs include"
    );
    assert!(
        !icons.contains("Token<Color>"),
        "低层 icons 模块不接收颜色：tone token 由消费组件/绘制入口解析"
    );
    for key in ["tokens::ICON_SM", "tokens::ICON_MD", "tokens::ICON_LG"] {
        assert!(icons_code.contains(key), "IconSize 必须映射 {key}");
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(manifest.join("build.rs").is_file(), "build.rs 必须存在");
    assert!(
        manifest.join("icon_gen.rs").is_file(),
        "生成器/校验器 icon_gen.rs 必须存在"
    );
    assert!(
        !manifest.join("src/icon_table.rs").exists(),
        "图标几何表在构建期生成到 OUT_DIR，不检入 src（避免手改生成物）"
    );
    let lib = strip_non_code(&read_public_file("lib.rs"));
    for forbidden in ["pub mod adapter", "pub mod icon_gen", "pub mod build"] {
        assert!(
            !lib.contains(forbidden),
            "生成器/适配层不得公开：发现 [{forbidden}]"
        );
    }
    // 绘制入口在私有 adapter：使用 GPUI 路径绘制（矢量），不做预栅格化位图/纹理缓存。
    let adapter = read_public_file("adapter/icon.rs");
    for needle in ["paint_path", "PathBuilder", "paint_icon", "icon_element"] {
        assert!(adapter.contains(needle), "adapter/icon.rs 应包含 {needle}");
    }
    assert!(
        !adapter.contains("resvg") && !adapter.contains("tiny_skia"),
        "图标绘制走 GPUI 路径绘制，不预栅格化"
    );
    // 低层图标元素原语：公开 IconGlyph（闭集/尺寸/tone/装饰性/可访问名称），节点与属性读取保持 crate 内。
    let icons = read_public_file("icons.rs");
    for needle in [
        "pub struct IconGlyph",
        "impl<M: Clone + 'static> From<IconGlyph> for Element<M>",
        "pub(crate) fn icon_glyph_of",
        "\"icon-glyph\"",
    ] {
        assert!(icons.contains(needle), "icons.rs 应包含 {needle}");
    }
    let glyph_code = strip_non_code(&icons);
    let start = glyph_code
        .find("impl IconGlyph {")
        .expect("icons.rs 应有 impl IconGlyph 块");
    let rest = &glyph_code[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |offset| offset + 3);
    let glyph_impl = &rest[..end];
    for needle in [
        "pub fn new(",
        "pub fn size(",
        "pub fn tone(",
        "pub fn decorative(",
        "pub fn accessible_name(",
    ] {
        assert!(glyph_impl.contains(needle), "IconGlyph 构造器缺少 {needle}");
    }
    assert!(
        !glyph_impl.contains("Color") && !glyph_impl.contains("f64") && !glyph_impl.contains("u32"),
        "IconGlyph 不接受裸颜色/裸像素（只接 IconSize/TextTone/AccessibleName 与 bool）"
    );
}

/// README §11 的「根重导出」清单必须与 `src/lib.rs` 的真实根导出双向一致。
///
/// 2026-12-27 API 审计发现该清单漏了 `TextInput`/`TextInputState`/`VirtualList` 三个根导出名
/// （此前 README 没有守卫，只有导出快照冻结 lib.rs）。这里把 README 清单也纳入守卫：
/// 清单里多写、少写、拼错名字都会失败；新增根导出时必须同时更新 lib.rs、导出快照与 README。
#[test]
fn readme_root_export_list_matches_lib_exports() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    let mut root_names: BTreeSet<String> = BTreeSet::new();
    for line in lib.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub use ") {
            let rest = rest.trim_end_matches(';');
            if let (Some(open), Some(close)) = (rest.find('{'), rest.rfind('}')) {
                for item in rest[open + 1..close].split(',') {
                    let name = item.trim();
                    if !name.is_empty() {
                        root_names.insert(name.to_string());
                    }
                }
            } else if let Some(name) = rest.rsplit("::").next() {
                let name = name.trim();
                if !name.is_empty() {
                    root_names.insert(name.to_string());
                }
            }
        }
    }
    assert!(
        !root_names.is_empty(),
        "lib.rs 应至少解析出一个根重导出名字"
    );
    let readme = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md"))
        .expect("读取 gelv/ui/README.md");
    let root_line = readme
        .lines()
        .find(|line| line.starts_with("- **根重导出：**"))
        .expect("gelv/ui/README.md 应有「根重导出」清单行（§11）");
    for name in &root_names {
        assert!(
            root_line.contains(&format!("`{name}`")),
            "gelv/ui/README.md 根重导出清单缺少 `{name}`（与 src/lib.rs / 导出快照不一致）"
        );
    }
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for span in root_line.split('`').skip(1).step_by(2) {
        listed.insert(span.trim().to_string());
    }
    let extra: Vec<&String> = listed.difference(&root_names).collect();
    assert!(
        extra.is_empty(),
        "gelv/ui/README.md 根重导出清单列出了 lib.rs 未导出的名字：{extra:?}"
    );
}
