//! M2 独立验收共用工具：真实主题文本、独立 CSS 解析、WCAG/sRGB 计算与文档抽取。
//!
//! 这里的解析与计算由 verifier 独立编写，不复用 `gelv-theme` 的内部实现；
//! 仅 `gelv_theme`/`gelv_token` 的公开 API 与被测主题文件、设计文档作为输入。
#![allow(dead_code)]
#![allow(unreachable_pub)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeCatalog, ThemeProfile, ThemeSource};
use gelv_token::{CssAdapter, KvAdapter};

/// 仓库根（worktree 根）。
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

/// `themes/` 目录。
pub fn themes_dir() -> PathBuf {
    repo_root().join("themes")
}

/// 读取文本文件，失败时带路径；换行统一成 LF，避免 Windows 检出下的 CRLF 干扰独立解析。
pub fn read_file(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// 读取 `docs/design/liyunian-gelv/<name>`。
pub fn design_doc(name: &str) -> String {
    read_file(
        repo_root()
            .join("docs")
            .join("design")
            .join("liyunian-gelv")
            .join(name),
    )
}

/// 读取 `docs/notes/<path>`；笔记按日期归档在子目录里，`<path>` 形如 `YYYY-MM-DD/YYYY-MM-DD-slug.md`。
pub fn notes_doc(relative_path: &str) -> String {
    read_file(repo_root().join("docs").join("notes").join(relative_path))
}

/// 内置 CSS 适配器。
pub fn css_adapter() -> Arc<dyn KvAdapter> {
    Arc::new(CssAdapter)
}

/// 仓库真实 `themes/` 装配出的 bundle（无任何夹具）。
pub fn real_bundle() -> ThemeBundle {
    ThemeBundle::from_theme_dir(themes_dir(), &css_adapter())
}

/// 仓库真实 `themes/` 四 profile 的完整准备结果。
pub fn real_catalog() -> ThemeCatalog {
    real_bundle()
        .prepare_all()
        .expect("the real themes must prepare without any fixture")
}

/// 用真实 `themes/` 文本装配 bundle，profile 按 `ThemeProfile::ALL` 顺序挂载。
pub fn bundle_from_text(base: &str, profiles: &[(ThemeProfile, String)]) -> ThemeBundle {
    let mut bundle = ThemeBundle::new(ThemeSource::css_inline("base", "base.css", base.to_owned()));
    for (profile, css) in profiles {
        bundle = bundle.with_profile(
            *profile,
            ThemeSource::css_inline(
                profile.name(),
                format!("{}.css", profile.name()),
                css.clone(),
            ),
        );
    }
    bundle
}

/// 真实主题文本（base + 四个 profile），用于在内存中改写后重跑 prepare。
#[derive(Debug, Clone)]
pub struct RealTheme {
    /// `themes/base.css` 文本。
    pub base: String,
    /// `themes/light.css` 文本。
    pub light: String,
    /// `themes/dark.css` 文本。
    pub dark: String,
    /// `themes/light-high.css` 文本。
    pub light_high: String,
    /// `themes/dark-high.css` 文本。
    pub dark_high: String,
}

impl RealTheme {
    /// 从仓库读取真实主题文本。
    pub fn load() -> Self {
        let read = |name: &str| read_file(themes_dir().join(name));
        Self {
            base: read("base.css"),
            light: read("light.css"),
            dark: read("dark.css"),
            light_high: read("light-high.css"),
            dark_high: read("dark-high.css"),
        }
    }

    /// 某个 profile 的文本。
    pub fn profile(&self, profile: ThemeProfile) -> &str {
        match profile {
            ThemeProfile::Light => &self.light,
            ThemeProfile::Dark => &self.dark,
            ThemeProfile::LightHigh => &self.light_high,
            ThemeProfile::DarkHigh => &self.dark_high,
        }
    }

    /// 某 profile 文本的可变引用。
    pub fn profile_mut(&mut self, profile: ThemeProfile) -> &mut String {
        match profile {
            ThemeProfile::Light => &mut self.light,
            ThemeProfile::Dark => &mut self.dark,
            ThemeProfile::LightHigh => &mut self.light_high,
            ThemeProfile::DarkHigh => &mut self.dark_high,
        }
    }

    /// 用当前文本装配 bundle（四个 profile 都在，顺序为 `ThemeProfile::ALL`）。
    pub fn bundle(&self) -> ThemeBundle {
        let profiles: Vec<(ThemeProfile, String)> = ThemeProfile::ALL
            .into_iter()
            .map(|profile| (profile, self.profile(profile).to_owned()))
            .collect();
        bundle_from_text(&self.base, &profiles)
    }
}

/// 唯一替换：`from` 必须恰好出现一次，否则立即失败，避免测试静默失配。
pub fn edit_once(text: &str, from: &str, to: &str) -> String {
    let count = text.matches(from).count();
    assert_eq!(
        count, 1,
        "edit anchor must appear exactly once: {from:?} (found {count})"
    );
    text.replacen(from, to, 1)
}

/// 在最后一个 `}` 之前插入一条 `--name: value;` 声明。
pub fn add_declaration(css: &str, declaration: &str) -> String {
    let index = css.rfind('}').expect("css must have a closing brace");
    format!(
        "{}\n    {declaration}\n{}",
        css[..index].trim_end(),
        &css[index..]
    )
}

/// 去掉 `/* ... */` 注释；字符串里的 `/*` 保持原样。
pub fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = '\0';
            for next in chars.by_ref() {
                if previous == '*' && next == '/' {
                    break;
                }
                previous = next;
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// 独立解析 `:root` 内的 `--name: value;` 声明，返回 name（不含 `--`）到原始值文本的映射。
/// 值可以跨行并包含括号、方括号与双引号字符串。
pub fn declarations(css: &str) -> BTreeMap<String, String> {
    let clean = strip_comments(css);
    let body_start = clean.find('{').expect(":root must have an opening brace") + 1;
    let body_end = clean.rfind('}').expect(":root must have a closing brace");
    let body: Vec<char> = clean[body_start..body_end].chars().collect();
    let mut index = 0_usize;
    let mut map = BTreeMap::new();
    while index < body.len() {
        while index < body.len() && body[index].is_whitespace() {
            index += 1;
        }
        if index >= body.len() {
            break;
        }
        assert!(
            body[index] == '-' && body.get(index + 1) == Some(&'-'),
            "expected a `--name` declaration at body offset {index}"
        );
        index += 2;
        let name_start = index;
        while index < body.len() && body[index] != ':' && !body[index].is_whitespace() {
            index += 1;
        }
        let name: String = body[name_start..index].iter().collect();
        while index < body.len() && body[index].is_whitespace() {
            index += 1;
        }
        assert_eq!(body[index], ':', "expected `:` after `--{name}`");
        index += 1;
        let value_start = index;
        let mut parens = 0_i32;
        let mut brackets = 0_i32;
        let mut in_string = false;
        let mut escaped = false;
        while index < body.len() {
            let ch = body[index];
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
            } else {
                match ch {
                    '"' => in_string = true,
                    '(' => parens += 1,
                    ')' => parens -= 1,
                    '[' => brackets += 1,
                    ']' => brackets -= 1,
                    ';' if parens == 0 && brackets == 0 => break,
                    _ => {}
                }
            }
            index += 1;
        }
        assert!(index < body.len(), "missing `;` after `--{name}`");
        let value: String = body[value_start..index].iter().collect();
        map.insert(name, value.trim().to_owned());
        index += 1;
    }
    map
}

/// 声明名映射为 token key：`color-bg-canvas` → `color.bg.canvas`。
pub fn declaration_key(name: &str) -> String {
    name.replace('-', ".")
}

/// 解析 `dp` 长度字面量（允许负号，由调用方决定用途）。
pub fn parse_dp(text: &str) -> f64 {
    let trimmed = text.trim();
    trimmed
        .strip_suffix("dp")
        .unwrap_or_else(|| panic!("length must end with dp: {text:?}"))
        .parse::<f64>()
        .unwrap_or_else(|error| panic!("invalid dp value {text:?}: {error}"))
}

/// 解析 `ms` 时长字面量。
pub fn parse_ms(text: &str) -> f64 {
    let trimmed = text.trim();
    trimmed
        .strip_suffix("ms")
        .unwrap_or_else(|| panic!("duration must end with ms: {text:?}"))
        .parse::<f64>()
        .unwrap_or_else(|error| panic!("invalid ms value {text:?}: {error}"))
}

/// 解析数字字面量。
pub fn parse_number(text: &str) -> f64 {
    text.trim()
        .parse::<f64>()
        .unwrap_or_else(|error| panic!("invalid number {text:?}: {error}"))
}

/// 解析 `cubic-bezier(a, b, c, d)` 为四个数字。
pub fn parse_easing(text: &str) -> [f64; 4] {
    let inner = text
        .trim()
        .strip_prefix("cubic-bezier(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("not a cubic-bezier: {text:?}"));
    let values: Vec<f64> = inner.split(',').map(parse_number).collect();
    let [x1, y1, x2, y2] = values.as_slice() else {
        panic!("cubic-bezier needs four numbers: {text:?}");
    };
    [*x1, *y1, *x2, *y2]
}

/// 解析 FontStack 的 CSS 列表字面量（普通 JSON 字符串数组）。
pub fn parse_font_stack(text: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(text.trim())
        .unwrap_or_else(|error| panic!("invalid font stack {text:?}: {error}"))
}

/// 解析 `#RRGGBB` / `#RRGGBBAA` 为 0..=1 分量（与 token 的十六进制规则一致，不做夹取）。
pub fn parse_hex(text: &str) -> Rgba {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("color must start with #: {text:?}"));
    assert!(
        digits.len() == 6 || digits.len() == 8,
        "color must be #RRGGBB or #RRGGBBAA: {text:?}"
    );
    let byte = |offset: usize| -> f64 {
        let pair = digits
            .get(offset..offset + 2)
            .unwrap_or_else(|| panic!("short color: {text:?}"));
        f64::from(u8::from_str_radix(pair, 16).unwrap_or_else(|_| panic!("bad hex: {text:?}")))
            / 255.0
    };
    Rgba {
        r: byte(0),
        g: byte(2),
        b: byte(4),
        a: if digits.len() == 8 { byte(6) } else { 1.0 },
    }
}

/// 由 `--name` 声明表解析某个颜色角色，沿同声明的 `var()` 引用追到十六进制字面量。
pub fn resolve_color(decls: &BTreeMap<String, String>, key: &str) -> Rgba {
    let name = key.replace('.', "-");
    let value = decls
        .get(&name)
        .unwrap_or_else(|| panic!("missing color declaration for {key}"));
    resolve_color_value(decls, value, 0)
}

/// 追 `var()` 颜色引用；深度上界防止测试自身死循环。
fn resolve_color_value(decls: &BTreeMap<String, String>, value: &str, depth: usize) -> Rgba {
    assert!(depth < 8, "color alias chain too deep: {value:?}");
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix("var(") {
        let inner = rest
            .strip_suffix(')')
            .unwrap_or_else(|| panic!("unterminated var(): {value:?}"));
        let name = inner
            .trim()
            .strip_prefix("--")
            .unwrap_or_else(|| panic!("var() expects --name: {value:?}"));
        let target = decls
            .get(name)
            .unwrap_or_else(|| panic!("missing alias target --{name}"));
        return resolve_color_value(decls, target, depth + 1);
    }
    parse_hex(trimmed)
}

/// sRGB 颜色（0..=1），用于独立 WCAG 与 source-over 计算。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    /// 红通道。
    pub r: f64,
    /// 绿通道。
    pub g: f64,
    /// 蓝通道。
    pub b: f64,
    /// alpha。
    pub a: f64,
}

impl Rgba {
    /// 规范化小写 `#rrggbbaa`。
    pub fn to_hex(self) -> String {
        fn channel(value: f64) -> u8 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
            byte
        }
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            channel(self.r),
            channel(self.g),
            channel(self.b),
            channel(self.a)
        )
    }

    /// sRGB 编码值上的 source-over：`out = src * a + dst * (1 - a)`。
    pub fn composite_over(self, backdrop: Self) -> Self {
        let keep = 1.0 - self.a;
        Self {
            r: self.r * self.a + backdrop.r * keep,
            g: self.g * self.a + backdrop.g * keep,
            b: self.b * self.a + backdrop.b * keep,
            a: self.a + backdrop.a * keep,
        }
    }

    /// WCAG 2.x 相对亮度：sRGB 线性化后按 0.2126/0.7152/0.0722 加权。
    pub fn luminance(self) -> f64 {
        fn linearize(channel: f64) -> f64 {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// WCAG 2.x 对比度：`(L_亮 + 0.05) / (L_暗 + 0.05)`。
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let first = self.luminance();
        let second = other.luminance();
        let (lighter, darker) = if first >= second {
            (first, second)
        } else {
            (second, first)
        };
        (lighter + 0.05) / (darker + 0.05)
    }
}

/// 按顶层分隔符切分（忽略圆括号、方括号与双引号字符串内部的分隔符）。
pub fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0_usize;
    let mut parens = 0_i32;
    let mut brackets = 0_i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => parens += 1,
            ')' => parens -= 1,
            '[' => brackets += 1,
            ']' => brackets -= 1,
            _ if ch == separator && parens == 0 && brackets == 0 => {
                parts.push(text[start..index].trim());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// 把 `name(...)` 拆成 `(name, inner)`。
pub fn call_parts(value: &str) -> (&str, &str) {
    let trimmed = value.trim();
    let open = trimmed
        .find('(')
        .unwrap_or_else(|| panic!("expected a call, got {value:?}"));
    assert!(
        trimmed.ends_with(')'),
        "expected a closed call, got {value:?}"
    );
    (&trimmed[..open], &trimmed[open + 1..trimmed.len() - 1])
}

/// 解析 `field: value, field: value` 形式的命名参数。
pub fn named_args(inner: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for part in split_top_level(inner, ',') {
        let (name, value) = part
            .split_once(':')
            .unwrap_or_else(|| panic!("expected `field: value`, got {part:?}"));
        let previous = map.insert(name.trim().to_owned(), value.trim().to_owned());
        assert!(previous.is_none(), "duplicate field {name:?}");
    }
    map
}

/// 从 `var(--a-b)` 取出映射后的 token key。
pub fn var_ref(value: &str) -> String {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix("var(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("expected var(--...), got {value:?}"));
    let name = inner
        .trim()
        .strip_prefix("--")
        .unwrap_or_else(|| panic!("var() expects --name: {value:?}"));
    declaration_key(name)
}

/// 取 `doc` 中 `anchor` 之后第一个由 `fence` 开始的代码块内容（直到同种闭合围栏）。
pub fn fenced_block<'a>(doc: &'a str, anchor: &str, fence: &str) -> &'a str {
    let start = doc
        .find(anchor)
        .unwrap_or_else(|| panic!("missing anchor `{anchor}`"));
    let rest = &doc[start..];
    let open = rest
        .find(fence)
        .unwrap_or_else(|| panic!("missing fence `{fence}`"));
    let content_start = open + fence.len();
    let closing = if fence.starts_with("```") {
        "```"
    } else {
        "~~~"
    };
    let end = rest[content_start..]
        .find(closing)
        .expect("closing fence must exist");
    &rest[content_start..content_start + end]
}

/// 解析 “key = value” 的文本块（`~~~text`），返回有序映射。
pub fn key_value_block(block: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (key, value) = trimmed
            .split_once('=')
            .unwrap_or_else(|| panic!("expected `key = value`, got {trimmed:?}"));
        map.insert(key.trim().to_owned(), value.trim().to_owned());
    }
    map
}

/// 从 `typography.md` §3 初版角色表抽取 `(key, font_size, line_height, font_weight, mono)`。
pub fn typography_roles_from_doc() -> Vec<(String, f64, f64, u16, bool)> {
    let doc = design_doc("typography.md");
    let anchor = "| 角色 token | 用途 | 初值（字号/行高/字重） |";
    let start = doc.find(anchor).expect("typography role table");
    let mut roles = Vec::new();
    for line in doc[start..].lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("| type.") {
            continue;
        }
        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        assert!(cells.len() >= 3, "short typography row: {trimmed}");
        let key = cells[0].trim_matches('`').to_owned();
        let spec = cells[2];
        let mono = spec.contains("Mono");
        let numbers: Vec<f64> = {
            let mut found = Vec::new();
            let mut current = String::new();
            for ch in spec.chars() {
                if ch.is_ascii_digit() || ch == '.' {
                    current.push(ch);
                } else if !current.is_empty() {
                    found.push(current.parse::<f64>().expect("number in typography table"));
                    current.clear();
                }
            }
            if !current.is_empty() {
                found.push(current.parse::<f64>().expect("number in typography table"));
            }
            found
        };
        assert_eq!(numbers.len(), 3, "expected 字号/行高/字重 in {trimmed}");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let weight = numbers[2] as u16;
        roles.push((key, numbers[0], numbers[1], weight, mono));
    }
    roles.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(roles.len(), 7, "typography.md must list seven type roles");
    roles
}

/// 从 emoji 资产切换记录 §5 的 CSS 块抽取三条 `font.*` 回退链（当前真值）。
///
/// 历史字体选型记录 `2026-12-26-font-selection.md` §9 保留原结论，不再作为当前链的核对依据；
/// 资产切换记录 §5 取代它，并写明取代关系。
pub fn documented_font_stacks() -> BTreeMap<String, Vec<String>> {
    let note = notes_doc("2026-12-26/2026-12-26-emoji-asset-switch.md");
    let block = fenced_block(&note, "## 5. 三条最终字体链（落盘值）", "```css");
    let mut stacks = BTreeMap::new();
    for line in block.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("--font-") else {
            continue;
        };
        let (name, value) = rest
            .split_once(':')
            .unwrap_or_else(|| panic!("bad font line: {trimmed}"));
        let value = value
            .trim()
            .strip_suffix(';')
            .unwrap_or_else(|| panic!("font line must end with `;`: {trimmed}"));
        let stack = parse_font_stack(value);
        stacks.insert(format!("font.{name}"), stack);
    }
    assert_eq!(stacks.len(), 3, "expected three documented font stacks");
    stacks
}
