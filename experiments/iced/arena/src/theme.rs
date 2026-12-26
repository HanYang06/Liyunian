//! Arena 主题层：真实 gelv-token 快照与 iced 类型之间的换算。
//!
//! 页面只从 ArenaTheme 取值，不直接接触快照。标准主题走 gelv-theme 的
//! ThemeBundle::from_theme_dir + prepare（角色清单、语义规则、对比度都真实通过）；
//! 传播实验用的 override 走 TokenStore 直接挂载 base + profile + override 源。
//! iced 只提供系统 DPI 的 scale_factor；这里的 ui_scale 是应用级缩放的乘数（arena 默认 1.0，
//! 100-200% 缩放通过渲染器 scale_factor 模拟有效 UiScale）。

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{
    Color as TokenColor, CssAdapter, Duration as TokenDuration, Easing, Elevation, FontStack,
    KvAdapter, Length, Number, SourceToken, TextStyle, ThemeSnapshot, Token, TokenStore,
};
use iced::font::{Family, Stretch, Style as FontStyle, Weight};
use iced::{Color, Font, Shadow, Vector};

use crate::tokens;

/// 仓库根下的 themes 目录（experiments/iced/arena 往上三层）。
pub fn themes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../themes")
}

/// 仓库根下的 assets/fonts 目录。
pub fn fonts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/fonts")
}

/// 证据目录：experiments/iced/evidence/arena。
pub fn evidence_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/arena")
}

/// 四个 profile 的界面短名。
pub const fn profile_label(profile: ThemeProfile) -> &'static str {
    match profile {
        ThemeProfile::Light => "亮色",
        ThemeProfile::Dark => "暗色",
        ThemeProfile::LightHigh => "亮高对比",
        ThemeProfile::DarkHigh => "暗高对比",
    }
}

/// 切换到下一个 profile（命令面板用）。
pub const fn next_profile(profile: ThemeProfile) -> ThemeProfile {
    match profile {
        ThemeProfile::Light => ThemeProfile::Dark,
        ThemeProfile::Dark => ThemeProfile::LightHigh,
        ThemeProfile::LightHigh => ThemeProfile::DarkHigh,
        ThemeProfile::DarkHigh => ThemeProfile::Light,
    }
}

/// 把 token 的 sRGB 颜色转成 iced 颜色（两者都按编码后的 sRGB 分量）。
pub fn color_to_iced(color: TokenColor) -> Color {
    Color::from_rgba(
        color.r() as f32,
        color.g() as f32,
        color.b() as f32,
        color.a() as f32,
    )
}

/// sRGB 编码值上的 source-over：前景叠在（不透明）底色上。
pub fn blend_over(foreground: Color, background: Color) -> Color {
    let a = foreground.a;
    Color::from_rgba(
        foreground.r * a + background.r * (1.0 - a),
        foreground.g * a + background.g * (1.0 - a),
        foreground.b * a + background.b * (1.0 - a),
        1.0,
    )
}

/// 把 iced 颜色转成 RGBA8（离屏缓冲/像素探针用）。
pub fn to_rgba8(color: Color) -> [u8; 4] {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    ]
}

/// 从本地字体资产注册到 iced 的全局字体系统。
///
/// iced 0.14 的全局字体系统是进程级 OnceLock，没有“替换”入口；这里只能把打包字体
/// 追加进 fontdb。回退解析仍走 cosmic-text 的 Windows PlatformFallback，而不是
/// themes/base.css 的 FontStack 顺序（限制见报告）。返回加载的文件名列表。
pub fn register_bundled_fonts() -> Result<Vec<String>, String> {
    let mut loaded = Vec::new();
    let root = fonts_dir();
    let mut files = Vec::new();
    collect_ttf(&root, &mut files)?;
    files.sort();
    let mut system = iced_graphics::text::font_system()
        .write()
        .map_err(|_| "无法写入 iced 字体系统".to_owned())?;
    for file in files {
        let bytes = std::fs::read(&file)
            .map_err(|error| format!("读取字体 {} 失败: {error}", file.display()))?;
        let name = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .to_string();
        system.load_font(Cow::Owned(bytes));
        loaded.push(name);
    }
    Ok(loaded)
}

fn collect_ttf(directory: &PathBuf, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("读取字体目录 {} 失败: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_ttf(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// 枚举 iced 全局字体系统里的族名与 face 数量。
pub fn font_families() -> Vec<(String, usize)> {
    use std::collections::BTreeMap;

    let mut system = iced_graphics::text::font_system()
        .write()
        .expect("写入字体系统");
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for face in system.raw().db().faces() {
        for (family, _) in &face.families {
            *counts.entry(family.clone()).or_default() += 1;
        }
    }
    counts.into_iter().collect()
}

/// 把任意 iced 字体族名映射成 'static 名称（Font::with_name 需要）。
fn static_family(name: &str) -> Option<&'static str> {
    match name {
        "Inter" => Some("Inter"),
        "Noto Sans SC" => Some("Noto Sans SC"),
        "JetBrains Mono" => Some("JetBrains Mono"),
        "Noto Sans Math" => Some("Noto Sans Math"),
        "Noto Sans Symbols 2" => Some("Noto Sans Symbols 2"),
        "Noto Color Emoji" => Some("Noto Color Emoji"),
        "Noto Emoji" => Some("Noto Emoji"),
        "Segoe UI" => Some("Segoe UI"),
        "Segoe UI Symbol" => Some("Segoe UI Symbol"),
        "Segoe UI Emoji" => Some("Segoe UI Emoji"),
        "Microsoft YaHei UI" => Some("Microsoft YaHei UI"),
        "SimSun-ExtB" => Some("SimSun-ExtB"),
        "Consolas" => Some("Consolas"),
        "sans-serif" => Some("sans-serif"),
        "monospace" => Some("monospace"),
        _ => None,
    }
}

/// 文本是否含 CJK 字符或全角标点（用于 arena 的按脚本选族绕法）。
pub fn needs_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F
        )
    })
}

/// 从 FontStack 里按脚本选一个已注册的 'static 族名。
///
/// 这是绕法：iced 没有按 FontStack 逐字形回退的接口；含中文的整段文本改选
/// FontStack 里的 Noto Sans SC（打包字体），纯拉丁文本用第一个族（Inter/JetBrains Mono）。
pub fn choose_family(stack: &FontStack, text: &str) -> &'static str {
    let names: Vec<&str> = stack
        .families()
        .iter()
        .map(|family| family.name())
        .collect();
    if needs_cjk(text) && names.contains(&"Noto Sans SC") {
        return "Noto Sans SC";
    }
    names
        .iter()
        .find_map(|name| static_family(name))
        .unwrap_or("Noto Sans SC")
}

/// 字重数值到 iced 字重。
pub fn weight_from_u16(value: u16) -> Weight {
    match value {
        0..=150 => Weight::Thin,
        151..=250 => Weight::ExtraLight,
        251..=350 => Weight::Light,
        351..=450 => Weight::Normal,
        451..=550 => Weight::Medium,
        551..=650 => Weight::Semibold,
        651..=750 => Weight::Bold,
        751..=850 => Weight::ExtraBold,
        _ => Weight::Black,
    }
}

/// 一个 profile 的已预热快照 + 应用级缩放。
#[derive(Clone)]
pub struct ArenaTheme {
    /// 当前 profile。
    pub profile: ThemeProfile,
    snapshot: ThemeSnapshot,
    /// 应用级 UI 缩放（arena 默认 1.0；100-200% 缩放由渲染器 scale_factor 模拟）。
    pub ui_scale: f32,
}

impl ArenaTheme {
    /// 用真实 themes 目录准备一个 profile。
    ///
    /// 无 override 时走 gelv-theme 的 ThemeBundle（角色/引用/语义/对比度全套检查）；
    /// 有 override 时走 TokenStore 直接挂 base + profile + override（只用于传播实验）。
    pub fn load(
        profile: ThemeProfile,
        ui_scale: f32,
        override_css: Option<&str>,
    ) -> Result<Self, String> {
        let themes = themes_dir();
        let snapshot = if let Some(css) = override_css {
            let store = TokenStore::new()
                .mount(SourceToken::css_file("base", themes.join("base.css")))
                .mount(SourceToken::css_file(
                    profile.name(),
                    themes.join(format!("{}.css", profile.name())),
                ))
                .mount(SourceToken::css_inline("override", "arena-override", css));
            store
                .with_demands(&tokens::demands())
                .prepare()
                .map_err(|error| error.to_string())?
        } else {
            let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
            let bundle = ThemeBundle::from_theme_dir(&themes, &adapter);
            bundle
                .prepare(profile)
                .map_err(|error| error.to_string())?
                .into_snapshot()
        };
        Ok(Self {
            profile,
            snapshot,
            ui_scale,
        })
    }

    /// 读取底层快照（探针用）。
    pub fn snapshot(&self) -> &ThemeSnapshot {
        &self.snapshot
    }

    /// 应用级缩放后的逻辑长度（dp）。
    fn scale_dp(&self, dp: f64) -> f32 {
        (dp * f64::from(self.ui_scale)) as f32
    }

    /// 取一个长度角色（已乘 ui_scale）。
    pub fn dp(&self, token: Token<Length>) -> f32 {
        self.scale_dp(self.snapshot.get(token).dp())
    }

    /// 取一个颜色角色。
    pub fn c(&self, token: Token<TokenColor>) -> Color {
        color_to_iced(self.snapshot.get(token))
    }

    /// 取一个数值角色（透明度/层级）。
    pub fn n(&self, token: Token<Number>) -> f64 {
        self.snapshot.get(token).get()
    }

    /// 取一个时长角色（毫秒）。
    pub fn duration_ms(&self, token: Token<TokenDuration>) -> f64 {
        self.snapshot.get(token).ms()
    }

    /// 取一个缓动角色（cubic-bezier 四参数）。
    pub fn easing(&self, token: Token<Easing>) -> (f64, f64, f64, f64) {
        let easing = self.snapshot.get(token);
        (easing.x1(), easing.y1(), easing.x2(), easing.y2())
    }

    /// 取一个排版角色的原始复合值。
    pub fn type_style(&self, token: Token<TextStyle>) -> TextStyle {
        self.snapshot.get(token)
    }

    /// 取一个字体角色的族名列表。
    pub fn font_names(&self, token: Token<FontStack>) -> Vec<String> {
        self.snapshot
            .get(token)
            .families()
            .iter()
            .map(|family| family.name().to_owned())
            .collect()
    }

    /// 取一个排版角色的字号（已乘 ui_scale）。
    pub fn font_size(&self, role: Token<TextStyle>) -> f32 {
        self.scale_dp(self.snapshot.get(role).font_size.dp())
    }

    /// 取一个排版角色的行高（已乘 ui_scale）。
    pub fn line_height(&self, role: Token<TextStyle>) -> f32 {
        self.scale_dp(self.snapshot.get(role).line_height.dp())
    }

    /// 按脚本给一段文本选字体族并组装 iced Font。
    pub fn font_for(&self, role: Token<TextStyle>, text: &str) -> Font {
        let style = self.snapshot.get(role);
        let family = choose_family(&style.font_family, text);
        Font {
            family: Family::Name(family),
            weight: weight_from_u16(style.font_weight.value()),
            stretch: Stretch::Normal,
            style: FontStyle::Normal,
        }
    }

    /// 指定族名 + 字重的 iced Font（字体/emoji 探针用）。
    pub fn named_font(&self, family: &'static str, weight: u16) -> Font {
        Font {
            family: Family::Name(family),
            weight: weight_from_u16(weight),
            stretch: Stretch::Normal,
            style: FontStyle::Normal,
        }
    }

    /// 取一个抬升角色的原始复合值。
    pub fn elevation(&self, token: Token<Elevation>) -> Elevation {
        self.snapshot.get(token)
    }

    /// 取一个抬升角色的阴影层，转成 iced Shadow（spread 被忽略，见报告）。
    pub fn shadows(&self, token: Token<Elevation>) -> Vec<Shadow> {
        self.elevation(token)
            .shadow
            .iter()
            .map(|layer| Shadow {
                color: color_to_iced(layer.color),
                offset: Vector::new(
                    self.scale_dp(layer.offset_x.dp()),
                    self.scale_dp(layer.offset_y.dp()),
                ),
                blur_radius: self.scale_dp(layer.blur.dp()),
            })
            .collect()
    }

    /// 取一个抬升角色的阴影层原始字段（探针记录 spread 用）。
    pub fn shadow_layers(&self, token: Token<Elevation>) -> Vec<gelv_token::ShadowLayer> {
        self.elevation(token).shadow
    }
}
