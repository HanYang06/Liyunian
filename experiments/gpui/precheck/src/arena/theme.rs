//! M3 擂台的主题层：用真实 `gelv-token` 的 `SourceToken::css_file` 读 `themes/`，
//! 再把 token 值换算成 GPUI 的像素、颜色、阴影与字体。
//!
//! 页面只拿 `ArenaTheme`，不直接接触 `ThemeSnapshot`；`ui_scale` 是擂台自己实现的
//! 应用级 UI 缩放（GPUI 0.3.0 只有系统 DPI 的 `scale_factor`，没有 UiScale 钩子），
//! 对所有长度/字号/行高统一乘系数。

use std::path::PathBuf;
use std::time::Duration;

use gelv_token::{
    Color, Duration as TokenDuration, Elevation, FontStack, Length, Number, SignedLength,
    SourceToken, TextStyle, ThemeSnapshot, Token, TokenStore,
};
use gpui::{
    BoxShadow, Font, FontFallbacks, FontStyle, FontWeight, Hsla, Pixels, Rgba, SharedString,
    Styled, font, px,
};

use super::tokens;

// 字体角色 font.ui / font.mono / font.emoji 已由 themes/base.css 落盘（真实 FontStack），
// arena 不再挂 inline 字体覆盖源；字体注册见 app.rs::register_fonts（assets/fonts 静态字体）。

/// 主题切换实验用的 overrides 源（只用于传播演示，不写回 themes/）。
pub const PROPAGATION_OVERRIDE_CSS: &str = r#":root {
    --color-accent-default: #b45309;
    --color-accent-hover: #92400e;
    --space-5: 20dp;
    --radius-4: 16dp;
}"#;

/// 四个配色 profile。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// 亮色常规对比度。
    Light,
    /// 暗色常规对比度。
    Dark,
    /// 亮色高对比。
    LightHigh,
    /// 暗色高对比。
    DarkHigh,
}

impl Profile {
    /// 四个 profile 的固定顺序。
    pub const ALL: [Profile; 4] = [
        Profile::Light,
        Profile::Dark,
        Profile::LightHigh,
        Profile::DarkHigh,
    ];

    /// 配色文件名（位于仓库 `themes/`）。
    pub fn file(self) -> &'static str {
        match self {
            Profile::Light => "light.css",
            Profile::Dark => "dark.css",
            Profile::LightHigh => "light-high.css",
            Profile::DarkHigh => "dark-high.css",
        }
    }

    /// 命令行/日志使用的短名。
    pub fn key(self) -> &'static str {
        match self {
            Profile::Light => "light",
            Profile::Dark => "dark",
            Profile::LightHigh => "light-high",
            Profile::DarkHigh => "dark-high",
        }
    }

    /// 界面上的中文名。
    pub fn label(self) -> &'static str {
        match self {
            Profile::Light => "亮色",
            Profile::Dark => "暗色",
            Profile::LightHigh => "亮高对比",
            Profile::DarkHigh => "暗高对比",
        }
    }

    /// 从命令行短名解析 profile。
    pub fn from_key(key: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| p.key() == key)
    }

    /// 下一个 profile（用于键盘/命令面板切换）。
    pub fn next(self) -> Profile {
        match self {
            Profile::Light => Profile::Dark,
            Profile::Dark => Profile::LightHigh,
            Profile::LightHigh => Profile::DarkHigh,
            Profile::DarkHigh => Profile::Light,
        }
    }
}

/// 仓库 `themes/` 目录：`experiments/gpui/precheck` 往上三层。
pub fn themes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("themes")
}

/// 把 sRGB token 颜色转成 GPUI 的 Hsla。
pub fn to_hsla(c: Color) -> Hsla {
    Rgba {
        r: c.r() as f32,
        g: c.g() as f32,
        b: c.b() as f32,
        a: c.a() as f32,
    }
    .into()
}

/// 从 token 快照换算出的排版属性。
#[derive(Clone)]
pub struct TextAttrs {
    /// GPUI 字体（主族 + 回退列表）。
    pub font: Font,
    /// 字号（已乘 ui_scale）。
    pub size: Pixels,
    /// 行高（已乘 ui_scale）。
    pub line_height: Pixels,
    /// 字重。
    pub weight: FontWeight,
}

/// 一个抬升等级的绘制参数：表面色、边界色、阴影层。
#[derive(Clone)]
pub struct ElevationPaint {
    /// 配对表面色（elevation.surface）。
    pub surface: Hsla,
    /// 配对边界色（elevation.border）。
    pub border: Option<Hsla>,
    /// 阴影层（blur 已按 σ 直接映射到 GPUI 的 blur_radius）。
    pub shadows: Vec<BoxShadow>,
}

/// 一个 profile + 一份已预热快照 + 应用级 UI 缩放。
#[derive(Clone)]
pub struct ArenaTheme {
    /// 当前 profile。
    pub profile: Profile,
    snapshot: ThemeSnapshot,
    /// 应用级 UI 缩放（1.0 / 1.25 / 1.5 / 2.0）。
    pub ui_scale: f32,
}

impl ArenaTheme {
    /// 用真实主题文件（themes/base.css + profile 配色 + 可选 override）准备一个 profile。
    pub fn load(
        profile: Profile,
        ui_scale: f32,
        override_css: Option<&str>,
    ) -> Result<Self, gelv_token::TokenError> {
        let themes = themes_dir();
        let mut store = TokenStore::new()
            .mount(SourceToken::css_file("base", themes.join("base.css")))
            .mount(SourceToken::css_file(
                profile.key(),
                themes.join(profile.file()),
            ));
        if let Some(css) = override_css {
            store = store.mount(SourceToken::css_inline("override", "arena-override", css));
        }
        let snapshot = store.with_demands(&tokens::demands()).prepare()?;
        Ok(Self {
            profile,
            snapshot,
            ui_scale,
        })
    }

    /// 只读访问快照，供 token 冒烟与传播对比使用（页面渲染不用它）。
    pub fn snapshot(&self) -> &ThemeSnapshot {
        &self.snapshot
    }

    /// 取颜色 token，转成 GPUI Hsla。
    pub fn color(&self, token: Token<Color>) -> Hsla {
        to_hsla(self.snapshot.get(token))
    }

    /// 取原始颜色 token（给传播对比用）。
    pub fn raw_color(&self, token: Token<Color>) -> Color {
        self.snapshot.get(token)
    }

    /// 取长度 token，换算成已乘 ui_scale 的物理无关逻辑像素。
    pub fn dp(&self, token: Token<Length>) -> Pixels {
        px(self.snapshot.get(token).dp() as f32 * self.ui_scale)
    }

    /// 取长度 token 的未缩放 dp 数值（响应式断点比较用）。
    pub fn length_dp(&self, token: Token<Length>) -> f32 {
        self.snapshot.get(token).dp() as f32
    }

    /// 取有符号长度 token（已乘 ui_scale）。
    pub fn signed(&self, token: Token<SignedLength>) -> Pixels {
        px(self.snapshot.get(token).dp() as f32 * self.ui_scale)
    }

    /// 取数值 token。
    pub fn number(&self, token: Token<Number>) -> f32 {
        self.snapshot.get(token).get() as f32
    }

    /// 取时长 token。
    pub fn duration(&self, token: Token<TokenDuration>) -> Duration {
        Duration::from_secs_f64(self.snapshot.get(token).ms() / 1000.0)
    }

    /// 把结构性常量（布局宽度、行高合成等）从 dp 换算成已缩放像素。
    pub fn logical(&self, dp: f32) -> Pixels {
        px(dp * self.ui_scale)
    }

    /// 把 token 里的法向偏移/σ 换算成已缩放像素。
    fn scaled_len(&self, dp: f64) -> Pixels {
        px(dp as f32 * self.ui_scale)
    }

    /// 取一个抬升等级：表面、边界、阴影层。
    pub fn elevation(&self, token: Token<Elevation>) -> ElevationPaint {
        let elevation = self.snapshot.get(token);
        let shadows = elevation
            .shadow
            .iter()
            .map(|layer| {
                BoxShadow::new(
                    self.scaled_len(layer.offset_x.dp()),
                    self.scaled_len(layer.offset_y.dp()),
                    to_hsla(layer.color),
                )
                .blur_radius(self.scaled_len(layer.blur.dp()))
                .spread_radius(self.scaled_len(layer.spread.dp()))
            })
            .collect();
        ElevationPaint {
            surface: to_hsla(elevation.surface),
            border: elevation.border.map(to_hsla),
            shadows,
        }
    }

    /// 取字体角色 token，转成带回退列表的 GPUI Font。
    pub fn font(&self, token: Token<FontStack>) -> Font {
        let stack = self.snapshot.get(token);
        let families: Vec<String> = stack
            .families()
            .iter()
            .map(|family| family.name().to_string())
            .collect();
        let primary: SharedString = families
            .first()
            .cloned()
            .unwrap_or_else(|| "Segoe UI".to_string())
            .into();
        let mut f = font(primary);
        if families.len() > 1 {
            f.fallbacks = Some(FontFallbacks::from_fonts(families[1..].to_vec()));
        }
        f
    }

    /// 取排版角色 token，换算成 GPUI 的字体/字号/行高/字重。
    pub fn text(&self, token: Token<TextStyle>) -> TextAttrs {
        let style = self.snapshot.get(token);
        // font_family 是 FontStack；TextStyle 里存的是已解析的链，直接构 Font。
        let families: Vec<String> = style
            .font_family
            .families()
            .iter()
            .map(|family| family.name().to_string())
            .collect();
        let primary: SharedString = families
            .first()
            .cloned()
            .unwrap_or_else(|| "Segoe UI".to_string())
            .into();
        let mut f = font(primary);
        if families.len() > 1 {
            f.fallbacks = Some(FontFallbacks::from_fonts(families[1..].to_vec()));
        }
        TextAttrs {
            font: f,
            size: self.scaled_len(style.font_size.dp()),
            line_height: self.scaled_len(style.line_height.dp()),
            weight: FontWeight(style.font_weight.value() as f32),
        }
    }

    /// 字体样式辅助（所有角色都用 Normal 字型，字重来自 token）。
    pub fn font_style(&self) -> FontStyle {
        FontStyle::Normal
    }
}

/// 把排版角色与颜色应用到任何 GPUI 元素 builder 上。
pub fn with_text<S: Styled>(s: S, attrs: &TextAttrs, color: Hsla) -> S {
    s.font(attrs.font.clone())
        .text_size(attrs.size)
        .line_height(attrs.line_height)
        .font_weight(attrs.weight)
        .text_color(color)
}
