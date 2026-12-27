#![allow(clippy::doc_markdown, clippy::too_many_lines)]
//! 组件 API 封口守卫（M5 `gelv-components`）：
//! 1) 根导出清单快照（所有模块私有，只经根 `pub use` 暴露名字）；
//! 2) 公共源码扫描：不出现 GPUI/底座标识符；
//! 3) 公共签名扫描：不出现裸值类型与裸数值（颜色/长度/字号/圆角只能在 `Token<...>` 或闭集里）；
//! 4) 样式面签名白名单：组件构造器/链式方法只接 token 句柄、闭集枚举、结构布尔、文本内容与子 Element；
//! 5) 组件 crate 不依赖 gpui/适配层，README 公开清单同步。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn src_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn read_public_file(name: &str) -> String {
    let path = src_dir().join(name);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("读取 {name} 失败: {error}"));
    text.replace("\r\n", "\n")
}

/// 公开源文件清单：新增公开模块/文件必须登记。
const PUBLIC_FILES: [&str; 26] = [
    "lib.rs",
    "badge.rs",
    "button.rs",
    "checkbox.rs",
    "control_size.rs",
    "dialog.rs",
    "divider.rs",
    "field.rs",
    "icon.rs",
    "icon_button.rs",
    "image.rs",
    "list_row.rs",
    "menu.rs",
    "popover.rs",
    "progress.rs",
    "radio_group.rs",
    "select.rs",
    "spinner.rs",
    "surface.rs",
    "switch.rs",
    "tabs.rs",
    "text_area.rs",
    "text_field.rs",
    "toast.rs",
    "tooltip.rs",
    "virtual_list.rs",
];

/// 公开样式面构造器文件（签名只允许 token 句柄/闭集/结构布尔/文本内容/子 Element）。
const STYLE_SURFACE_FILES: [&str; 22] = [
    "badge.rs",
    "button.rs",
    "checkbox.rs",
    "dialog.rs",
    "divider.rs",
    "icon.rs",
    "icon_button.rs",
    "image.rs",
    "list_row.rs",
    "menu.rs",
    "popover.rs",
    "progress.rs",
    "radio_group.rs",
    "select.rs",
    "spinner.rs",
    "surface.rs",
    "switch.rs",
    "tabs.rs",
    "text_area.rs",
    "text_field.rs",
    "toast.rs",
    "tooltip.rs",
];

/// 底座标识符（公共文件里不得出现；`Element` 是 gelv_ui 的公开元素类型，不在此列）。
const FORBIDDEN_BASE_IDENTIFIERS: [&str; 27] = [
    "gpui",
    "gpui_platform",
    "accesskit",
    "accesskit_windows",
    "Window",
    "App",
    "Entity",
    "Context",
    "Render",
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
    "FontId",
    "Application",
];

/// 裸值类型/裸数值：公共签名里不得出现（只能在 `Token<...>` 或闭集枚举里）。
const FORBIDDEN_VALUE_TYPES: [&str; 19] = [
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
    "f32",
    "f64",
    "u32",
    "i32",
    "u64",
    "i64",
    "usize",
    "isize",
    "u16",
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

/// 去掉注释与字符串/字符字面量，只保留代码（换行保留）。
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

/// 从根 `pub use` 语句抽出导出名字（支持跨行与 `{}` 分组）。
fn exported_names(lib_code: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut rest = lib_code;
    while let Some(start) = rest.find("pub use ") {
        let after = &rest[start + "pub use ".len()..];
        let Some(end) = after.find(';') else {
            break;
        };
        let statement = &after[..end];
        if let Some(open) = statement.find('{') {
            let Some(close) = statement.rfind('}') else {
                rest = &after[end + 1..];
                continue;
            };
            for item in statement[open + 1..close].split(',') {
                let name = item.trim();
                if !name.is_empty() {
                    names.insert(name.to_string());
                }
            }
        } else if let Some(name) = statement.rsplit("::").next() {
            let name = name.trim();
            if !name.is_empty() {
                names.insert(name.to_string());
            }
        }
        rest = &after[end + 1..];
    }
    names
}

#[test]
fn export_list_matches_frozen_snapshot() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        !lib.contains("pub mod "),
        "gelv-components 的模块保持私有，公开名字只经根 pub use 重导出"
    );
    let names = exported_names(&lib);
    let expected: BTreeSet<String> = [
        "AccessibleName",
        "Adaptive",
        "Badge",
        "Box",
        "Button",
        "Checkbox",
        "ControlSize",
        "CrossAxis",
        "Dialog",
        "DialogSize",
        "DismissReason",
        "Divider",
        "Element",
        "Grid",
        "GridTrack",
        "HStack",
        "Icon",
        "IconButton",
        "IconName",
        "IconSize",
        "Image",
        "ImageFit",
        "ImageSource",
        "ListRow",
        "MainAxis",
        "Menu",
        "MenuEntry",
        "MenuItem",
        "OverlayAlign",
        "OverlayPlacement",
        "OverlaySide",
        "Popover",
        "Progress",
        "RadioGroup",
        "RadioGroupDirection",
        "RadioOption",
        "ScrollAlign",
        "ScrollArea",
        "ScrollAxis",
        "ScrollBarVisibility",
        "ScrollState",
        "Select",
        "SelectOption",
        "SizeClass",
        "SizeRule",
        "Spacer",
        "SplitDirection",
        "SplitPane",
        "SplitRatio",
        "Spinner",
        "SplitState",
        "StatusTone",
        "Surface",
        "Switch",
        "TabItem",
        "Tabs",
        "Text",
        "TextAlign",
        "TextArea",
        "TextAreaHeight",
        "TextField",
        "TextInputState",
        "TextOverflow",
        "TextRole",
        "TextTone",
        "TextWrap",
        "Toast",
        "ToastEndReason",
        "ToastHost",
        "ToastHostState",
        "ToastId",
        "ToastTone",
        "Tooltip",
        "UiError",
        "VStack",
        "VirtualItemHeight",
        "VirtualList",
        "VirtualListState",
        "box_model",
        "tokens",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(
        names, expected,
        "gelv-components 根导出清单变了：新增/删除公开名字必须同步快照并评审"
    );
}

#[test]
fn public_code_never_mentions_backend_types() {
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
        "组件公共代码里出现了底座/绘制标识符（页面可导入的名字不得有 GPUI 类型）:\n{}",
        violations.join("\n")
    );
}

#[test]
fn public_signatures_never_expose_bare_style_values() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_VALUE_TYPES.into_iter().collect();
    let mut violations = Vec::new();
    for file in PUBLIC_FILES {
        let code = strip_non_code(&read_public_file(file));
        for (is_public, name, signature) in fn_signatures(&code) {
            if !is_public {
                continue;
            }
            let stripped = strip_token_generics(&signature_type_text(&signature));
            for identifier in identifiers(&stripped) {
                if forbidden.contains(identifier.as_str()) {
                    // 豁免：Progress::value 的 f64 是归一化进度值域 0.0..=1.0（数据语义，
                    // 不是颜色/长度/字号等样式量）；组件内部把越界与 NaN 夹取后再转 FillWeight。
                    if file == "progress.rs" && name == "value" && identifier == "f64" {
                        continue;
                    }
                    violations.push(format!(
                        "{file}: fn {name} 的签名出现裸样式/裸数值 [{identifier}]"
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "组件公开签名不得出现裸颜色/裸长度/裸数值（只在 Token<...> 或闭集里）:\n{}",
        violations.join("\n")
    );
}

#[test]
fn style_surface_builders_only_accept_semantic_controls() {
    let allowed: BTreeSet<&str> = [
        "self",
        "mut",
        "Self",
        "bool",
        "impl",
        "Into",
        "IntoIterator",
        "Item",
        "SizeRule",
        "Element",
        "M",
        "IconName",
        "IconSize",
        "TextTone",
        "AccessibleName",
        "ControlSize",
        "ImageSource",
        "ImageFit",
        "String",
        "str",
        "Fn",
        "K",
        "Option",
        "RadioGroupDirection",
        "RadioOption",
        "SelectOption",
        "TabItem",
        "TextAreaHeight",
        "TextInputState",
        "V",
        "static",
        "u8",
        // 批 4：浮层共享类型、组件闭集/数据语义值与诊断返回类型。
        "OverlayPlacement",
        "DismissReason",
        "DialogSize",
        "StatusTone",
        "MenuEntry",
        "MenuItem",
        "ToastHostState",
        "ToastId",
        "ToastEndReason",
        "Toast",
        "Result",
        "UiError",
        // Progress::value 的归一化进度值域（0.0..=1.0），非样式量。
        "f64",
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
                        "{file}: fn {name} 的参数/返回类型里出现非白名单标识符 [{identifier}]（裸样式入口？）"
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "组件构造器只能接受 token 句柄、闭集枚举、结构布尔、文本内容与子 Element:\n{}",
        violations.join("\n")
    );
}

#[test]
fn crate_does_not_depend_on_gpui_and_readme_lists_public_names() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cargo = fs::read_to_string(manifest.join("Cargo.toml")).expect("读取 Cargo.toml");
    assert!(
        !cargo.contains("gpui"),
        "gelv-components 不依赖 gpui/gpui_platform（只依赖 gelv-ui 公开 API）"
    );
    let readme = fs::read_to_string(manifest.join("README.md")).expect("读取 README.md");
    for name in [
        "Text",
        "Icon",
        "IconName",
        "IconSize",
        "Surface",
        "Divider",
        "Badge",
        "Button",
        "Checkbox",
        "IconButton",
        "Image",
        "ImageSource",
        "ImageFit",
        "ControlSize",
        "AccessibleName",
        "tokens",
        "Element",
        "Checkbox",
        "ListRow",
        "RadioGroup",
        "RadioGroupDirection",
        "RadioOption",
        "ScrollAlign",
        "ScrollArea",
        "ScrollAxis",
        "ScrollBarVisibility",
        "ScrollState",
        "SplitDirection",
        "SplitPane",
        "SplitRatio",
        "SplitState",
        "Switch",
        "TabItem",
        "Tabs",
        "TextArea",
        "TextAreaHeight",
        "TextField",
        "TextInputState",
        "VirtualItemHeight",
        "VirtualList",
        "VirtualListState",
        "Tooltip",
        "Popover",
        "Menu",
        "MenuItem",
        "MenuEntry",
        "Dialog",
        "DialogSize",
        "Toast",
        "ToastHost",
        "ToastHostState",
        "ToastId",
        "ToastEndReason",
        "ToastTone",
        "Spinner",
        "Progress",
        "StatusTone",
        "DismissReason",
        "OverlayPlacement",
        "OverlaySide",
        "OverlayAlign",
        "Select",
        "SelectOption",
    ] {
        assert!(readme.contains(name), "README 公开 API 清单缺少 {name}");
    }
    for file in [
        "badge.rs",
        "button.rs",
        "checkbox.rs",
        "control_size.rs",
        "divider.rs",
        "field.rs",
        "icon.rs",
        "icon_button.rs",
        "image.rs",
        "list_row.rs",
        "radio_group.rs",
        "surface.rs",
        "switch.rs",
        "tabs.rs",
        "text_area.rs",
        "text_field.rs",
        "dialog.rs",
        "menu.rs",
        "popover.rs",
        "progress.rs",
        "spinner.rs",
        "toast.rs",
        "tooltip.rs",
        "select.rs",
        "virtual_list.rs",
    ] {
        assert!(
            manifest.join("src").join(file).is_file(),
            "组件源文件 {file} 应存在"
        );
    }
}
