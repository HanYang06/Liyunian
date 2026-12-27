//! 图标源生成器与校验器：构建期（`build.rs`）与测试共用，不进入运行时。
//!
//! 读取 `assets/icons/registry.json` 与 `src/*.svg`，按受限子集（只允许 `path` 与 `circle`、
//! 绝对/相对 M/L/H/V/Z 路径、根描边约定）解析为规范化几何，并核对画布、内容区、关键线、
//! 描边属性、名字格式、唯一性、登记表与源文件集合一致。任何缺失或损坏都返回可读中文错误，
//! 由 `build.rs` 让整个 crate 构建失败，不在运行时占位。
#![allow(
    dead_code,
    unreachable_pub,
    clippy::doc_markdown,
    clippy::too_many_lines
)]

use std::fmt::Write as _;
use std::path::Path;

/// 设计规格的 v0 起点词表与稳定顺序（同时是 `Icon` 枚举与生成表的顺序）。
pub const EXPECTED_NAMES: [&str; 14] = [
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
];

/// 画布边长（图标单位）。
pub const CANVAS: f64 = 24.0;
/// 内容区最小坐标（安全边距 2）。
pub const CONTENT_MIN: f64 = 2.0;
/// 内容区最大坐标。
pub const CONTENT_MAX: f64 = 22.0;
/// 主描边宽度（图标单位）。
pub const STROKE_WIDTH: f64 = 2.0;
const SVG_NS: &str = "http://www.w3.org/2000/svg";
const EPS: f64 = 1e-6;
const ROOT_ATTRS: [&str; 8] = [
    "viewBox",
    "width",
    "height",
    "fill",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
];

/// 规范化路径命令（相对坐标已转绝对，H/V 已转为 LineTo）。
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// 移到子路径起点。
    MoveTo(f64, f64),
    /// 直线到目标点。
    LineTo(f64, f64),
    /// 闭合当前子路径。
    Close,
}

/// 规范化图元：轮廓描边路径、轮廓描边圆或实心圆点。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// 描边路径（圆头端点、圆角连接、currentColor）。
    StrokePath(Vec<Cmd>),
    /// 描边圆（`fill=none`、`stroke=currentColor`）。
    StrokeCircle {
        /// 圆心 x。
        cx: f64,
        /// 圆心 y。
        cy: f64,
        /// 半径。
        r: f64,
    },
    /// 实心圆点（`fill=currentColor`、`stroke=none`）。
    FilledCircle {
        /// 圆心 x。
        cx: f64,
        /// 圆心 y。
        cy: f64,
        /// 半径。
        r: f64,
    },
}

/// 墨迹外接范围（含描边外缘，图标单位）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkBounds {
    /// 最小 x。
    pub min_x: f64,
    /// 最小 y。
    pub min_y: f64,
    /// 最大 x。
    pub max_x: f64,
    /// 最大 y。
    pub max_y: f64,
}

/// 一个图标的生成结果。
#[derive(Clone, Debug, PartialEq)]
pub struct IconEntry {
    /// 图标名。
    pub name: String,
    /// 规范化图元（按源文件顺序）。
    pub shapes: Vec<Shape>,
    /// 墨迹外接范围。
    pub ink_bounds: InkBounds,
}

/// 整份生成结果（按词表稳定顺序）。
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    /// 14 个图标。
    pub icons: Vec<IconEntry>,
}

/// 解析并校验图标资产目录，返回规范化生成结果；失败时返回全部可读错误。
pub fn generate(assets_dir: &Path) -> Result<Generated, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let registry_path = assets_dir.join("registry.json");
    let registry_text = match std::fs::read_to_string(&registry_path) {
        Ok(text) => text,
        Err(error) => {
            return Err(vec![format!(
                "读取登记表失败 {}: {error}",
                registry_path.display()
            )]);
        }
    };
    let registry: serde_json::Value = match serde_json::from_str(&registry_text) {
        Ok(value) => value,
        Err(error) => return Err(vec![format!("登记表 registry.json 不是合法 JSON: {error}")]),
    };
    check_registry_header(&registry, &mut errors);
    let mut names: Vec<String> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    match registry.get("icons").and_then(serde_json::Value::as_array) {
        Some(icons) => {
            for (index, entry) in icons.iter().enumerate() {
                let Some(name) = entry.get("name").and_then(serde_json::Value::as_str) else {
                    errors.push(format!("icons[{index}] 缺少字符串字段 name"));
                    continue;
                };
                if let Err(message) = validate_name(name) {
                    errors.push(format!("图标名 `{name}` 非法：{message}"));
                }
                if !seen.insert(name.to_string()) {
                    errors.push(format!("图标名 `{name}` 重复登记"));
                }
                names.push(name.to_string());
                for field in ["description", "source", "origin", "license"] {
                    let ok = entry
                        .get(field)
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|value| !value.trim().is_empty());
                    if !ok {
                        errors.push(format!("图标 `{name}` 的登记项缺少非空字段 `{field}`"));
                    }
                }
                if let Some(source) = entry.get("source").and_then(serde_json::Value::as_str) {
                    let expected = format!("src/{name}.svg");
                    if source != expected {
                        errors.push(format!(
                            "图标 `{name}` 的 source 应为 `{expected}`，实际为 `{source}`"
                        ));
                    }
                }
                match entry.get("aliases").and_then(serde_json::Value::as_array) {
                    Some(list) if list.is_empty() => {}
                    Some(_) => errors.push(format!(
                        "图标 `{name}` 的 aliases 必须为空（v0 不支持别名）"
                    )),
                    None => errors.push(format!("图标 `{name}` 缺少 aliases 数组")),
                }
            }
        }
        None => errors.push("登记表缺少 icons 数组".to_string()),
    }
    let expected: Vec<String> = EXPECTED_NAMES
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    if names != expected {
        for name in EXPECTED_NAMES {
            if !names.iter().any(|found| found == name) {
                errors.push(format!(
                    "登记表缺少图标 `{name}`（14 个名字须与设计规格一致）"
                ));
            }
        }
        for name in &names {
            if !EXPECTED_NAMES.contains(&name.as_str()) {
                errors.push(format!("登记表包含规格外名字 `{name}`"));
            }
        }
        let same_set = names.len() == EXPECTED_NAMES.len()
            && EXPECTED_NAMES
                .iter()
                .all(|name| names.iter().any(|found| found == name));
        if same_set && seen.len() == names.len() {
            errors.push(format!(
                "图标登记顺序必须与设计规格一致（{EXPECTED_NAMES:?}）"
            ));
        }
    }
    let src_dir = assets_dir.join("src");
    match std::fs::read_dir(&src_dir) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("svg") {
                    let stem = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or_default()
                        .to_string();
                    if !EXPECTED_NAMES.contains(&stem.as_str()) {
                        errors.push(format!("src 下存在未登记的 SVG 文件 `{stem}.svg`"));
                    }
                }
            }
        }
        Err(error) => errors.push(format!("读取图标源目录失败 {}: {error}", src_dir.display())),
    }
    let mut icons: Vec<IconEntry> = Vec::new();
    for name in EXPECTED_NAMES {
        let path = src_dir.join(format!("{name}.svg"));
        if !path.is_file() {
            errors.push(format!("缺少图标源文件 src/{name}.svg"));
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                errors.push(format!("读取 src/{name}.svg 失败: {error}"));
                continue;
            }
        };
        match parse_icon(name, &text) {
            Ok((shapes, ink_bounds)) => {
                if let Err(message) = validate_icon(name, &shapes, ink_bounds) {
                    errors.push(message);
                }
                icons.push(IconEntry {
                    name: name.to_string(),
                    shapes,
                    ink_bounds,
                });
            }
            Err(message) => errors.push(message),
        }
    }
    if errors.is_empty() {
        Ok(Generated { icons })
    } else {
        Err(errors)
    }
}

/// 核对登记表顶层字段（schemaVersion/canvas/stroke/license）。
fn check_registry_header(registry: &serde_json::Value, errors: &mut Vec<String>) {
    let number = |value: Option<&serde_json::Value>, expected: f64| -> bool {
        value
            .and_then(serde_json::Value::as_f64)
            .is_some_and(|found| (found - expected).abs() < EPS)
    };
    let text = |value: Option<&serde_json::Value>, expected: &str| -> bool {
        value.and_then(serde_json::Value::as_str) == Some(expected)
    };
    if registry
        .get("schemaVersion")
        .and_then(serde_json::Value::as_u64)
        != Some(1)
    {
        errors.push("登记表 schemaVersion 必须为 1".to_string());
    }
    let canvas = registry.get("canvas");
    let canvas_ok = canvas.is_some_and(|canvas| {
        number(canvas.get("width"), 24.0)
            && number(canvas.get("height"), 24.0)
            && text(canvas.get("viewBox"), "0 0 24 24")
            && canvas.get("contentArea").is_some_and(|area| {
                number(area.get("x"), 2.0)
                    && number(area.get("y"), 2.0)
                    && number(area.get("width"), 20.0)
                    && number(area.get("height"), 20.0)
            })
    });
    if !canvas_ok {
        errors
            .push("登记表 canvas 必须为 24×24、viewBox 0 0 24 24、内容区 (2,2) 20×20".to_string());
    }
    let stroke = registry.get("stroke");
    let stroke_ok = stroke.is_some_and(|stroke| {
        number(stroke.get("width"), 2.0)
            && text(stroke.get("cap"), "round")
            && text(stroke.get("join"), "round")
            && text(stroke.get("color"), "currentColor")
    });
    if !stroke_ok {
        errors.push(
            "登记表 stroke 必须为 width=2、cap=round、join=round、color=currentColor".to_string(),
        );
    }
    if registry
        .get("license")
        .and_then(|license| license.get("status"))
        .and_then(serde_json::Value::as_str)
        .is_none_or(str::is_empty)
    {
        errors.push("登记表 license 缺少 status".to_string());
    }
}

/// 校验图标名：小写 ASCII 字母/数字/连字符，不能为空、不能首尾或连续连字符。
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("名字不能为空".to_string());
    }
    if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return Err("连字符不能位于首尾或连续出现".to_string());
    }
    for ch in name.chars() {
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-') {
            return Err(format!(
                "只允许小写 ASCII 字母、数字与连字符（发现 `{ch}`）"
            ));
        }
    }
    Ok(())
}

/// 解析并校验单个 SVG 源，返回规范化图元与墨迹外接范围。
pub fn parse_icon(name: &str, text: &str) -> Result<(Vec<Shape>, InkBounds), String> {
    let document = roxmltree::Document::parse(text)
        .map_err(|error| format!("图标 `{name}`：SVG 不是格式良好的 XML（{error}）"))?;
    let root = document.root_element();
    let tag = root.tag_name();
    if tag.name() != "svg" || tag.namespace() != Some(SVG_NS) {
        return Err(format!(
            "图标 `{name}`：根元素必须是带 SVG 命名空间（{SVG_NS}）的 <svg>"
        ));
    }
    for attribute in root.attributes() {
        let attr_name = attribute.name();
        if attribute.namespace().is_some() {
            return Err(format!(
                "图标 `{name}`：根元素不允许命名空间属性 `{attr_name}`"
            ));
        }
        if attr_name == "xmlns" {
            if attribute.value() != SVG_NS {
                return Err(format!("图标 `{name}`：xmlns 必须为 {SVG_NS}"));
            }
            continue;
        }
        if !ROOT_ATTRS.contains(&attr_name) {
            return Err(format!(
                "图标 `{name}`：根元素不允许属性 `{attr_name}`（不得有 style/transform/事件/滤镜等）"
            ));
        }
    }
    for (attr, expected) in [
        ("viewBox", "0 0 24 24"),
        ("width", "24"),
        ("height", "24"),
        ("fill", "none"),
        ("stroke", "currentColor"),
        ("stroke-width", "2"),
        ("stroke-linecap", "round"),
        ("stroke-linejoin", "round"),
    ] {
        match root.attribute(attr) {
            Some(value) if value == expected => {}
            Some(value) => {
                return Err(format!(
                    "图标 `{name}`：根属性 {attr} 必须为 `{expected}`，实际为 `{value}`"
                ));
            }
            None => {
                return Err(format!("图标 `{name}`：根元素缺少属性 {attr}=`{expected}`"));
            }
        }
    }
    let mut shapes: Vec<Shape> = Vec::new();
    for child in root.children() {
        match child.node_type() {
            roxmltree::NodeType::Element => {
                let child_tag = child.tag_name();
                if child_tag.namespace() != Some(SVG_NS) {
                    return Err(format!(
                        "图标 `{name}`：不允许非 SVG 命名空间元素 `{}`",
                        child_tag.name()
                    ));
                }
                match child_tag.name() {
                    "path" => shapes.push(parse_path_element(name, &child)?),
                    "circle" => shapes.push(parse_circle_element(name, &child)?),
                    other => {
                        return Err(format!(
                            "图标 `{name}`：非法元素 <{other}>（只允许 path 与 circle）"
                        ));
                    }
                }
            }
            roxmltree::NodeType::Text => {
                if !child.text().unwrap_or_default().trim().is_empty() {
                    return Err(format!(
                        "图标 `{name}`：不允许文本内容（只允许 path 与 circle）"
                    ));
                }
            }
            roxmltree::NodeType::Comment => {}
            _ => {
                return Err(format!(
                    "图标 `{name}`：不允许的 XML 节点（只允许 path 与 circle）"
                ));
            }
        }
    }
    if shapes.is_empty() {
        return Err(format!(
            "图标 `{name}`：没有任何图元（至少一个 path 或 circle）"
        ));
    }
    let mut bounds: Option<InkBounds> = None;
    for shape in &shapes {
        bounds = Some(match bounds {
            Some(current) => union(current, shape_bounds(shape)),
            None => shape_bounds(shape),
        });
    }
    Ok((
        shapes,
        bounds.unwrap_or(InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        }),
    ))
}

/// 检查子元素属性：拒绝命名空间属性、未知属性与 style/transform/事件等。
fn check_child_attrs(
    name: &str,
    node: &roxmltree::Node<'_, '_>,
    allowed: &[&str],
) -> Result<(), String> {
    let element = node.tag_name().name();
    for attribute in node.attributes() {
        let attr_name = attribute.name();
        if attribute.namespace().is_some() {
            return Err(format!(
                "图标 `{name}`：<{element}> 不允许命名空间属性 `{attr_name}`"
            ));
        }
        if !allowed.contains(&attr_name) {
            return Err(format!(
                "图标 `{name}`：<{element}> 不允许属性 `{attr_name}`（不得有 style/transform/事件/滤镜等）"
            ));
        }
    }
    Ok(())
}

/// 解析 `path`：只允许轮廓描边（fill=none、stroke=currentColor），M/L/H/V/Z 路径。
fn parse_path_element(name: &str, node: &roxmltree::Node<'_, '_>) -> Result<Shape, String> {
    check_child_attrs(name, node, &["d", "fill", "stroke"])?;
    let fill = node.attribute("fill").unwrap_or("none");
    let stroke = node.attribute("stroke").unwrap_or("currentColor");
    if fill != "none" && fill != "currentColor" {
        return Err(format!(
            "图标 `{name}`：path 的 fill 只能是 none 或 currentColor，实际为 `{fill}`"
        ));
    }
    if stroke != "none" && stroke != "currentColor" {
        return Err(format!(
            "图标 `{name}`：path 的 stroke 只能是 none 或 currentColor，实际为 `{stroke}`"
        ));
    }
    if fill == "currentColor" {
        return Err(format!(
            "图标 `{name}`：path 只允许轮廓描边（fill=none）；实心细节只能用 circle"
        ));
    }
    if stroke == "none" {
        return Err(format!("图标 `{name}`：path 必须使用 currentColor 描边"));
    }
    let data = node
        .attribute("d")
        .ok_or_else(|| format!("图标 `{name}`：path 缺少属性 d"))?;
    let commands = parse_path_data(name, data)?;
    validate_axis_integers(name, &commands)?;
    Ok(Shape::StrokePath(commands))
}

/// 解析 `circle`：描边圆（整数圆心/半径、fill=none）或实心点（直径 3–4、fill=currentColor、stroke=none）。
fn parse_circle_element(name: &str, node: &roxmltree::Node<'_, '_>) -> Result<Shape, String> {
    check_child_attrs(name, node, &["cx", "cy", "r", "fill", "stroke"])?;
    let read = |attr: &str| -> Result<f64, String> {
        let raw = node
            .attribute(attr)
            .ok_or_else(|| format!("图标 `{name}`：circle 缺少属性 {attr}"))?;
        let value = raw
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("图标 `{name}`：circle 的 {attr} 不是数字（`{raw}`）"))?;
        if !value.is_finite() {
            return Err(format!("图标 `{name}`：circle 的 {attr} 必须是有限数"));
        }
        Ok(value)
    };
    let cx = read("cx")?;
    let cy = read("cy")?;
    let r = read("r")?;
    if r <= 0.0 {
        return Err(format!("图标 `{name}`：circle 的半径必须为正"));
    }
    let fill = node.attribute("fill").unwrap_or("none");
    let stroke = node.attribute("stroke").unwrap_or("currentColor");
    if fill != "none" && fill != "currentColor" {
        return Err(format!(
            "图标 `{name}`：circle 的 fill 只能是 none 或 currentColor，实际为 `{fill}`"
        ));
    }
    if stroke != "none" && stroke != "currentColor" {
        return Err(format!(
            "图标 `{name}`：circle 的 stroke 只能是 none 或 currentColor，实际为 `{stroke}`"
        ));
    }
    if fill == "currentColor" {
        if stroke != "none" {
            return Err(format!(
                "图标 `{name}`：实心点必须 fill=currentColor 且 stroke=none"
            ));
        }
        if !(1.5 - EPS..=2.0 + EPS).contains(&r) {
            return Err(format!(
                "图标 `{name}`：实心点直径必须在 3–4 单位（r ∈ 1.5..=2），实际 r={r}"
            ));
        }
        return Ok(Shape::FilledCircle { cx, cy, r });
    }
    if stroke == "none" {
        return Err(format!("图标 `{name}`：描边圆必须使用 currentColor 描边"));
    }
    for (label, value) in [("cx", cx), ("cy", cy), ("r", r)] {
        if !is_integer(value) {
            return Err(format!(
                "图标 `{name}`：描边圆的 {label} 必须使用整数坐标/半径（实际 {value}）"
            ));
        }
    }
    Ok(Shape::StrokeCircle { cx, cy, r })
}

/// 解析路径数据为规范化命令（支持 M/L/H/V/Z 及其相对形式与隐式重复）。
pub fn parse_path_data(name: &str, data: &str) -> Result<Vec<Cmd>, String> {
    let chars: Vec<char> = data.chars().collect();
    let mut index = 0usize;
    let mut commands: Vec<Cmd> = Vec::new();
    let mut current = (0.0f64, 0.0f64);
    let mut start = (0.0f64, 0.0f64);
    let mut command: Option<char> = None;
    loop {
        skip_separators(&chars, &mut index);
        if index >= chars.len() {
            break;
        }
        let ch = chars[index];
        if ch.is_ascii_alphabetic() {
            if !"MmLlHhVvZz".contains(ch) {
                return Err(format!(
                    "图标 `{name}`：不支持的路径命令 `{ch}`（只支持 M/L/H/V/Z）"
                ));
            }
            command = Some(ch);
            index += 1;
            if ch == 'Z' || ch == 'z' {
                commands.push(Cmd::Close);
                current = start;
                command = None;
                skip_separators(&chars, &mut index);
                if index < chars.len() && !chars[index].is_ascii_alphabetic() {
                    return Err(format!("图标 `{name}`：Z 命令不接受参数"));
                }
                continue;
            }
        } else if command.is_none() {
            return Err(format!("图标 `{name}`：路径数据在命令之前出现坐标"));
        }
        let active = command.unwrap_or('L');
        let mut groups = 0usize;
        loop {
            skip_separators(&chars, &mut index);
            if index >= chars.len() || chars[index].is_ascii_alphabetic() {
                break;
            }
            match active {
                'M' | 'm' | 'L' | 'l' => {
                    let x = read_number(name, &chars, &mut index, data)?;
                    let y = read_number(name, &chars, &mut index, data)?;
                    let (nx, ny) = if active.is_ascii_lowercase() {
                        (current.0 + x, current.1 + y)
                    } else {
                        (x, y)
                    };
                    if groups == 0 && (active == 'M' || active == 'm') {
                        commands.push(Cmd::MoveTo(nx, ny));
                        start = (nx, ny);
                    } else {
                        commands.push(Cmd::LineTo(nx, ny));
                    }
                    current = (nx, ny);
                    if active == 'M' {
                        command = Some('L');
                    } else if active == 'm' {
                        command = Some('l');
                    }
                }
                'H' | 'h' => {
                    let x = read_number(name, &chars, &mut index, data)?;
                    let nx = if active == 'h' { current.0 + x } else { x };
                    commands.push(Cmd::LineTo(nx, current.1));
                    current = (nx, current.1);
                }
                'V' | 'v' => {
                    let y = read_number(name, &chars, &mut index, data)?;
                    let ny = if active == 'v' { current.1 + y } else { y };
                    commands.push(Cmd::LineTo(current.0, ny));
                    current = (current.0, ny);
                }
                _ => return Err(format!("图标 `{name}`：不支持的路径命令 `{active}`")),
            }
            groups += 1;
        }
        if groups == 0 {
            return Err(format!("图标 `{name}`：路径命令 `{active}` 缺少参数"));
        }
    }
    if commands.is_empty() {
        return Err(format!("图标 `{name}`：路径数据为空"));
    }
    Ok(commands)
}

/// 跳过路径分隔符（空白与逗号）。
fn skip_separators(chars: &[char], index: &mut usize) {
    while *index < chars.len() && (chars[*index].is_whitespace() || chars[*index] == ',') {
        *index += 1;
    }
}

/// 读取一个路径数值（支持符号、小数与指数）。
fn read_number(name: &str, chars: &[char], index: &mut usize, data: &str) -> Result<f64, String> {
    skip_separators(chars, index);
    let begin = *index;
    if *index < chars.len() && (chars[*index] == '+' || chars[*index] == '-') {
        *index += 1;
    }
    let mut digits = 0usize;
    while *index < chars.len() && chars[*index].is_ascii_digit() {
        *index += 1;
        digits += 1;
    }
    if *index < chars.len() && chars[*index] == '.' {
        *index += 1;
        while *index < chars.len() && chars[*index].is_ascii_digit() {
            *index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return Err(format!("图标 `{name}`：路径坐标缺失或非法（`{data}`）"));
    }
    if *index < chars.len() && (chars[*index] == 'e' || chars[*index] == 'E') {
        *index += 1;
        if *index < chars.len() && (chars[*index] == '+' || chars[*index] == '-') {
            *index += 1;
        }
        let mut exponent_digits = 0usize;
        while *index < chars.len() && chars[*index].is_ascii_digit() {
            *index += 1;
            exponent_digits += 1;
        }
        if exponent_digits == 0 {
            return Err(format!("图标 `{name}`：路径指数缺失（`{data}`）"));
        }
    }
    let token: String = chars[begin..*index].iter().collect();
    let value = token
        .parse::<f64>()
        .map_err(|_| format!("图标 `{name}`：路径坐标非法（`{token}`）"))?;
    if !value.is_finite() {
        return Err(format!("图标 `{name}`：路径坐标必须是有限数（`{token}`）"));
    }
    Ok(value)
}

/// 整数坐标判断（容差内）。
fn is_integer(value: f64) -> bool {
    (value - value.round()).abs() < 1e-9
}

/// 横平竖直的线段必须使用整数中心线坐标（保证 24dp 档描边边缘落在整像素）。
fn validate_axis_integers(name: &str, commands: &[Cmd]) -> Result<(), String> {
    let mut current = (0.0f64, 0.0f64);
    let mut start = (0.0f64, 0.0f64);
    let check = |a: (f64, f64), b: (f64, f64)| -> Result<(), String> {
        let horizontal = (a.1 - b.1).abs() < 1e-9;
        let vertical = (a.0 - b.0).abs() < 1e-9;
        if horizontal && !vertical {
            for (label, value) in [("x1", a.0), ("x2", b.0), ("y", a.1)] {
                if !is_integer(value) {
                    return Err(format!(
                        "图标 `{name}`：水平主干中心线必须使用整数坐标（{label}={value}）"
                    ));
                }
            }
        } else if vertical && !horizontal {
            for (label, value) in [("x", a.0), ("y1", a.1), ("y2", b.1)] {
                if !is_integer(value) {
                    return Err(format!(
                        "图标 `{name}`：垂直主干中心线必须使用整数坐标（{label}={value}）"
                    ));
                }
            }
        }
        Ok(())
    };
    for command in commands {
        match command {
            Cmd::MoveTo(x, y) => {
                current = (*x, *y);
                start = current;
            }
            Cmd::LineTo(x, y) => {
                check(current, (*x, *y))?;
                current = (*x, *y);
            }
            Cmd::Close => {
                check(current, start)?;
                current = start;
            }
        }
    }
    Ok(())
}

/// 一个图元的墨迹外接范围（描边路径/圆按描边半径 1 向外扩展；实心点按半径）。
pub fn shape_bounds(shape: &Shape) -> InkBounds {
    match shape {
        Shape::StrokePath(commands) => {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for command in commands {
                if let Cmd::MoveTo(x, y) | Cmd::LineTo(x, y) = command {
                    min_x = min_x.min(*x);
                    min_y = min_y.min(*y);
                    max_x = max_x.max(*x);
                    max_y = max_y.max(*y);
                }
            }
            let half = STROKE_WIDTH / 2.0;
            InkBounds {
                min_x: min_x - half,
                min_y: min_y - half,
                max_x: max_x + half,
                max_y: max_y + half,
            }
        }
        Shape::StrokeCircle { cx, cy, r } => {
            let outer = r + STROKE_WIDTH / 2.0;
            InkBounds {
                min_x: cx - outer,
                min_y: cy - outer,
                max_x: cx + outer,
                max_y: cy + outer,
            }
        }
        Shape::FilledCircle { cx, cy, r } => InkBounds {
            min_x: cx - r,
            min_y: cy - r,
            max_x: cx + r,
            max_y: cy + r,
        },
    }
}

fn union(left: InkBounds, right: InkBounds) -> InkBounds {
    InkBounds {
        min_x: left.min_x.min(right.min_x),
        min_y: left.min_y.min(right.min_y),
        max_x: left.max_x.max(right.max_x),
        max_y: left.max_y.max(right.max_y),
    }
}

fn bounds_close(left: InkBounds, right: InkBounds) -> bool {
    (left.min_x - right.min_x).abs() < EPS
        && (left.min_y - right.min_y).abs() < EPS
        && (left.max_x - right.max_x).abs() < EPS
        && (left.max_y - right.max_y).abs() < EPS
}

const CONTENT_BOUNDS: InkBounds = InkBounds {
    min_x: CONTENT_MIN,
    min_y: CONTENT_MIN,
    max_x: CONTENT_MAX,
    max_y: CONTENT_MAX,
};

/// 校验图标的墨迹范围、中心、关键线与特殊形状约定。
pub fn validate_icon(name: &str, shapes: &[Shape], ink: InkBounds) -> Result<(), String> {
    if ink.min_x < CONTENT_MIN - EPS
        || ink.min_y < CONTENT_MIN - EPS
        || ink.max_x > CONTENT_MAX + EPS
        || ink.max_y > CONTENT_MAX + EPS
    {
        return Err(format!(
            "图标 `{name}`：墨迹越界（含描边外缘 x∈[{:.2},{:.2}]、y∈[{:.2},{:.2}]，须落在 x,y ∈ [2,22] 内容区内）",
            ink.min_x, ink.max_x, ink.min_y, ink.max_y
        ));
    }
    let mid_x = f64::midpoint(ink.min_x, ink.max_x);
    let mid_y = f64::midpoint(ink.min_y, ink.max_y);
    if (mid_x - 12.0).abs() > EPS || (mid_y - 12.0).abs() > EPS {
        return Err(format!(
            "图标 `{name}`：墨迹外接范围中心 ({mid_x:.2}, {mid_y:.2}) 不在画布中心 (12, 12)"
        ));
    }
    if matches!(name, "info" | "success" | "error") {
        let has_keyline_circle = shapes.iter().any(|shape| {
            matches!(
                shape,
                Shape::StrokeCircle { cx, cy, r }
                    if (cx - 12.0).abs() < EPS && (cy - 12.0).abs() < EPS && (r - 9.0).abs() < EPS
            )
        });
        if !has_keyline_circle {
            return Err(format!(
                "图标 `{name}`：关键线必须是直径 20 的圆形（圆心 (12,12)、r=9、描边外缘直径 20）"
            ));
        }
        if !bounds_close(ink, CONTENT_BOUNDS) {
            return Err(format!(
                "图标 `{name}`：圆形关键线的墨迹外接范围必须为 [2,22]×[2,22]"
            ));
        }
        return Ok(());
    }
    if name == "warning" {
        let has_triangle = shapes.iter().any(|shape| match shape {
            Shape::StrokePath(commands) => {
                let points: Vec<(f64, f64)> = commands
                    .iter()
                    .filter_map(|command| match command {
                        Cmd::MoveTo(x, y) | Cmd::LineTo(x, y) => Some((*x, *y)),
                        Cmd::Close => None,
                    })
                    .collect();
                let closed = commands.iter().any(|command| matches!(command, Cmd::Close));
                closed && points.len() == 3 && bounds_close(shape_bounds(shape), CONTENT_BOUNDS)
            }
            _ => false,
        });
        if !has_triangle {
            return Err(format!(
                "图标 `{name}`：关键线必须是落在 20×20 内容区内的三角形（闭合三顶点描边路径，外接范围 [2,22]×[2,22]）"
            ));
        }
        return Ok(());
    }
    let half_x = (ink.max_x - ink.min_x) / 2.0;
    let half_y = (ink.max_y - ink.min_y) / 2.0;
    let fits = (half_x <= 9.0 + EPS && half_y <= 9.0 + EPS)
        || (half_x <= 10.0 + EPS && half_y <= 8.0 + EPS)
        || (half_x <= 8.0 + EPS && half_y <= 10.0 + EPS);
    if !fits {
        return Err(format!(
            "图标 `{name}`：墨迹外接范围（半宽 {half_x:.2}、半高 {half_y:.2}）超出关键线（正方形 18×18 / 竖长方形 16×20 / 横长方形 20×16）"
        ));
    }
    Ok(())
}

/// 名字转 Rust 枚举变体名（`kebab-case` → `PascalCase`）。
pub fn pascal_case(name: &str) -> String {
    let mut out = String::new();
    for part in name.split('-') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.extend(chars);
        }
    }
    out
}

/// f64 输出为合法的 Rust 字面量（整数保留 `.0`，保证 `5` 与 `5.0` 一致）。
fn num(value: f64) -> String {
    if value == 0.0 {
        "0.0".to_string()
    } else {
        format!("{value:?}")
    }
}

/// 生成可被 `src/icons.rs` `include!` 的只读几何表源码。
pub fn render_table(generated: &Generated) -> String {
    let mut out = String::new();
    out.push_str(
        "// @generated by build.rs from assets/icons（registry.json + src/*.svg）；不要手改。\n",
    );
    out.push_str(
        "// 由 gelv/ui/build.rs 在构建期重新生成到 OUT_DIR；资产改动或校验失败会在构建期暴露。\n",
    );
    let _ = writeln!(
        out,
        "const ICON_GEOMETRIES: [IconGeometry; {}] = [",
        generated.icons.len()
    );
    for icon in &generated.icons {
        let _ = writeln!(out, "    IconGeometry {{");
        let _ = writeln!(out, "        icon: Icon::{},", pascal_case(&icon.name));
        out.push_str("        shapes: &[\n");
        for shape in &icon.shapes {
            match shape {
                Shape::StrokePath(commands) => {
                    out.push_str("            IconShape::StrokePath(&[\n");
                    for command in commands {
                        match command {
                            Cmd::MoveTo(x, y) => {
                                let _ = writeln!(
                                    out,
                                    "                IconPathCommand::MoveTo({}, {}),",
                                    num(*x),
                                    num(*y)
                                );
                            }
                            Cmd::LineTo(x, y) => {
                                let _ = writeln!(
                                    out,
                                    "                IconPathCommand::LineTo({}, {}),",
                                    num(*x),
                                    num(*y)
                                );
                            }
                            Cmd::Close => out.push_str("                IconPathCommand::Close,\n"),
                        }
                    }
                    out.push_str("            ]),\n");
                }
                Shape::StrokeCircle { cx, cy, r } => {
                    let _ = writeln!(
                        out,
                        "            IconShape::StrokeCircle {{ cx: {}, cy: {}, r: {} }},",
                        num(*cx),
                        num(*cy),
                        num(*r)
                    );
                }
                Shape::FilledCircle { cx, cy, r } => {
                    let _ = writeln!(
                        out,
                        "            IconShape::FilledCircle {{ cx: {}, cy: {}, r: {} }},",
                        num(*cx),
                        num(*cy),
                        num(*r)
                    );
                }
            }
        }
        out.push_str("        ],\n");
        let bounds = icon.ink_bounds;
        let _ = writeln!(
            out,
            "        ink_bounds: IconInkBounds {{ min_x: {}, min_y: {}, max_x: {}, max_y: {} }},",
            num(bounds.min_x),
            num(bounds.min_y),
            num(bounds.max_x),
            num(bounds.max_y)
        );
        out.push_str("    },\n");
    }
    out.push_str("];\n");
    out
}
