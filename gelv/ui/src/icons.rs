//! 图标管线：闭集图标标识、尺寸档与只读几何表（平台无关）。
//!
//! 几何在构建期由 `build.rs` 从 `assets/icons/registry.json` 与 `src/*.svg` 生成到 `OUT_DIR`
//! 并被本模块 `include!`；源文件只允许 `path` 与 `circle`、根描边约定（`currentColor`、宽 2、
//! 圆头端点/圆角连接）与 24×24 画布，校验（越界、关键线、非法元素/属性、名字格式与唯一性、
//! 登记表与文件集合一致）失败会让构建失败。运行时**不解析 SVG、不读图标文件、不联网**，
//! 也没有占位图；缺失/损坏资产不会进入运行时。
//!
//! 本模块只提供低层公开接口：
//! - [`Icon`]：14 个 v0 图标名的闭集（稳定顺序与 `assets/icons/registry.json` 一致），
//!   `name()` 给出连字符名字（`Display` 同用这个名字），`from_name` 做反向映射；名称唯一。
//! - [`IconSize`]：三档尺寸（Sm/Md/Lg），只映射到 `size.icon.sm/md/lg` 语义 token，
//!   不接收页面像素值；[`IconSize::dp`] 经已预热 [`Theme`] 解析 dp 值。
//! - [`icon_geometry`]、[`IconGeometry`]、[`IconShape`]、[`IconPathCommand`]、
//!   [`IconInkBounds`]：只读几何表（规范化路径命令、描边圆、实心点、墨迹外接范围与
//!   画布/描边/内容区常量），供绘制层、几何快照与 `Icon`/`IconButton` 组件消费。
//!
//! 颜色不在本模块：绘制入口（crate 私有 `adapter::icon`）接收由语义 tone token（`color.text.*`、
//! `color.info.default`/`success.default`/`warning.default`/`danger.default` 等）经主题快照
//! 解析后的 sRGB 值；图标本身不接受裸颜色或裸尺寸。装饰性/信息性语义与可访问名称由
//! `Icon`/`IconButton` 组件与运行时语义树处理，本模块只提供节点属性（`IconGlyph`）而不直接建语义节点。绘制按目标尺寸与有效缩放从几何矢量重画
//! （不预栅格化、不拉伸），DPI/UiScale 改变后以新物理像素重画。

use std::any::Any;
use std::fmt;

use gelv_token::{Length, Token};

use crate::accessible_name::AccessibleName;
use crate::element::{Element, ElementNode};
use crate::theme::Theme;
use crate::tokens;
use crate::typography::TextTone;

/// 图标画布边长（图标单位）。
pub const ICON_CANVAS: f64 = 24.0;
/// 内容区最小坐标（四周 2 单位安全边距）。
pub const ICON_CONTENT_MIN: f64 = 2.0;
/// 内容区最大坐标（墨迹含描边外缘必须落在 `[2, 22]`）。
pub const ICON_CONTENT_MAX: f64 = 22.0;
/// 主描边宽度（图标单位，居中于路径；端点圆头、连接圆角）。
pub const ICON_STROKE_WIDTH: f64 = 2.0;
/// 图标光学中心（画布中心，关键线与墨迹外接范围的共同中心）。
pub const ICON_CENTER: (f64, f64) = (12.0, 12.0);

/// 闭集图标标识（v0 起点词表的 14 个名字，顺序与 `assets/icons/registry.json` 一致）。
///
/// 名字是系统词汇：页面只能从闭集里选择，不能传 SVG、路径数据、图片或在运行时注册新图标。
/// `gelv_components` 的 `IconName` 与本枚举一一映射（变体名相同、稳定顺序相同）；别名只用于已发布名字
/// 在弃用迁移期的兼容，v0 没有任何别名。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Icon {
    /// `check`：勾选、已选中。
    Check,
    /// `minus`：部分选中、移除。
    Minus,
    /// `close`：关闭、清除、取消。
    Close,
    /// `search`：搜索。
    Search,
    /// `plus`：添加、增加。
    Plus,
    /// `more-horizontal`：更多操作。
    MoreHorizontal,
    /// `chevron-down`：向下、展开。
    ChevronDown,
    /// `chevron-up`：向上、折叠。
    ChevronUp,
    /// `chevron-left`：向左。
    ChevronLeft,
    /// `chevron-right`：向右。
    ChevronRight,
    /// `info`：信息提示。
    Info,
    /// `success`：成功、已完成。
    Success,
    /// `warning`：警告。
    Warning,
    /// `error`：错误、失败。
    Error,
}

impl Icon {
    /// 全部图标，按词表稳定顺序（与生成几何表、`registry.json` 的 `icons` 顺序一致）。
    pub const ALL: [Self; 14] = [
        Self::Check,
        Self::Minus,
        Self::Close,
        Self::Search,
        Self::Plus,
        Self::MoreHorizontal,
        Self::ChevronDown,
        Self::ChevronUp,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::Info,
        Self::Success,
        Self::Warning,
        Self::Error,
    ];

    /// 稳定索引（0..14；与生成几何表的下标一致）。
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// 连字符名字（如 `more-horizontal`），也是登记表与源文件名使用的名字。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Minus => "minus",
            Self::Close => "close",
            Self::Search => "search",
            Self::Plus => "plus",
            Self::MoreHorizontal => "more-horizontal",
            Self::ChevronDown => "chevron-down",
            Self::ChevronUp => "chevron-up",
            Self::ChevronLeft => "chevron-left",
            Self::ChevronRight => "chevron-right",
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// 由连字符名字反查图标；未知名字返回 `None`（运行时没有缺省占位图）。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.name() == name)
    }
}

impl fmt::Display for Icon {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// 图标尺寸档（三档；默认中档由消费组件决定）。
///
/// 每档只映射到主题 token，[`IconSize::dp`] 经已预热 [`Theme`] 取当前有效 dp 值；
/// 页面与调用方不能传像素值，24 单位网格按档位等比缩放，不单独为某档重画。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconSize {
    /// 小档：`size.icon.sm`（初值 16dp）。
    Sm,
    /// 中档：`size.icon.md`（初值 20dp）。
    Md,
    /// 大档：`size.icon.lg`（初值 24dp）。
    Lg,
}

impl IconSize {
    /// 全部尺寸档，按小到大顺序。
    pub const ALL: [Self; 3] = [Self::Sm, Self::Md, Self::Lg];

    /// 对应的主题语义长度 token（`size.icon.sm` / `size.icon.md` / `size.icon.lg`）。
    #[must_use]
    pub const fn token(self) -> Token<Length> {
        match self {
            Self::Sm => tokens::ICON_SM,
            Self::Md => tokens::ICON_MD,
            Self::Lg => tokens::ICON_LG,
        }
    }

    /// 从已预热主题解析该档位的 dp 值（布局盒边长；`size.icon.*` 决定，不由页面给像素）。
    #[must_use]
    pub fn dp(self, theme: &Theme) -> f64 {
        theme.snapshot().get(self.token()).dp()
    }
}

/// 规范化路径命令（相对坐标已转绝对、H/V 已转 [`IconPathCommand::LineTo`]；整数关键线坐标保留）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconPathCommand {
    /// 移到子路径起点。
    MoveTo(f64, f64),
    /// 直线到目标点。
    LineTo(f64, f64),
    /// 闭合当前子路径。
    Close,
}

/// 图标图元（只读几何表的一部分）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconShape {
    /// 轮廓描边路径（`currentColor`、宽 2 单位、圆头端点、圆角连接）。
    StrokePath(&'static [IconPathCommand]),
    /// 轮廓描边圆（如关键线圆环；`fill=none`、`stroke=currentColor`）。
    StrokeCircle {
        /// 圆心 x（图标单位）。
        cx: f64,
        /// 圆心 y（图标单位）。
        cy: f64,
        /// 半径（图标单位；描边外缘半径为 `r + 1`）。
        r: f64,
    },
    /// 实心圆点（`fill=currentColor`、`stroke=none`；直径 3–4 单位）。
    FilledCircle {
        /// 圆心 x（图标单位）。
        cx: f64,
        /// 圆心 y（图标单位）。
        cy: f64,
        /// 半径（图标单位）。
        r: f64,
    },
}

/// 墨迹外接范围（含描边外缘，图标单位；画面坐标原点在左上）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconInkBounds {
    /// 最小 x。
    pub min_x: f64,
    /// 最小 y。
    pub min_y: f64,
    /// 最大 x。
    pub max_x: f64,
    /// 最大 y。
    pub max_y: f64,
}

/// 一个图标的只读几何（生成表项）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconGeometry {
    /// 对应图标。
    pub icon: Icon,
    /// 规范化图元（按源文件顺序；路径/圆/实心点）。
    pub shapes: &'static [IconShape],
    /// 墨迹外接范围（含描边外缘；关键线与光学中心均为 `(12, 12)`）。
    pub ink_bounds: IconInkBounds,
}

include!(concat!(env!("OUT_DIR"), "/icon_table.rs"));

#[cfg(test)]
#[path = "../icon_gen.rs"]
mod icon_gen;

/// 读取图标的只读几何（索引到 14 项生成表；不解析 SVG、不读文件）。
#[must_use]
pub fn icon_geometry(icon: Icon) -> &'static IconGeometry {
    &ICON_GEOMETRIES[icon.index()]
}

/// 低层图标元素原语（`Icon` 组件与 `Button`/`IconButton` 图标槽的展开目标）。
///
/// 只携带语义属性：图标、尺寸档、文字语义 tone、装饰性/可访问名称；不接收裸颜色或像素，
/// 不建语义节点。默认装饰性（对辅助技术隐藏）；调用 [`IconGlyph::accessible_name`] 后成为
/// 信息性图标（语义角色 Image + 显式名称；名称不从图标登记名推断）。`decorative(false)` 而
/// 未给名称是静态校验错误（信息图标必须有名称）。颜色由适配层按 `tone` 的语义 token 解析；
/// 矢量绘制走 crate 私有 `adapter::icon`；运行时 lowering/挂载与语义树输出已接入（`runtime.rs` 的
/// `icon-glyph` 分支与 `semantics_runtime` 的 `emit_icon`）；`Element` 节点只存属性，crate 内用 `icon_glyph_of` 读取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconGlyph {
    icon: Icon,
    size: IconSize,
    tone: TextTone,
    decorative: bool,
    accessible_name: Option<AccessibleName>,
}

impl IconGlyph {
    /// 用图标名构造：默认中档（`size.icon.md`）、`TextTone::Primary`、装饰性、无名称。
    #[must_use]
    pub fn new(icon: Icon) -> Self {
        Self {
            icon,
            size: IconSize::Md,
            tone: TextTone::Primary,
            decorative: true,
            accessible_name: None,
        }
    }

    /// 尺寸档（只接 [`IconSize`]，不接收像素值）。
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// 语义 tone（只接 [`TextTone`]；颜色由适配层按 `color.text.*` token 解析，不接裸颜色）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 是否装饰性（默认 true：语义隐藏）；`false` 时必须同时给出可访问名称。
    #[must_use]
    pub fn decorative(mut self, decorative: bool) -> Self {
        self.decorative = decorative;
        self
    }

    /// 信息性图标的显式可访问名称（同时标记为非装饰性）；图标登记名不会自动成为名称。
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<AccessibleName>) -> Self {
        self.accessible_name = Some(name.into());
        self.decorative = false;
        self
    }

    /// crate 内：图标标识（运行时 lowering/绘制用）。
    #[must_use]
    #[allow(dead_code)] // 运行时/语义接线后消费。
    pub(crate) fn icon(&self) -> Icon {
        self.icon
    }

    /// crate 内：尺寸档（运行时 lowering/布局用）。
    #[must_use]
    #[allow(dead_code)] // 运行时/语义接线后消费。
    pub(crate) fn glyph_size(&self) -> IconSize {
        self.size
    }

    /// crate 内：语义 tone（适配层取色用）。
    #[must_use]
    #[allow(dead_code)] // 运行时/语义接线后消费。
    pub(crate) fn glyph_tone(&self) -> TextTone {
        self.tone
    }

    /// crate 内：是否装饰性（语义构建器隐藏/暴露用）。
    #[must_use]
    #[allow(dead_code)] // 运行时/语义接线后消费。
    pub(crate) fn is_decorative(&self) -> bool {
        self.decorative
    }

    /// crate 内：信息性图标的可访问名称（Image 角色 + 名称的来源）。
    #[must_use]
    #[allow(dead_code)] // 运行时/语义接线后消费。
    pub(crate) fn name(&self) -> Option<&AccessibleName> {
        self.accessible_name.as_ref()
    }
}

/// `IconGlyph` 的元素节点（crate 私有）：子元素为空；装饰性图标隐藏，信息性图标缺名是静态诊断。
struct IconGlyphNode {
    glyph: IconGlyph,
}

impl<M: Clone + 'static> ElementNode<M> for IconGlyphNode {
    fn diagnostic(&self) -> Option<String> {
        if !self.glyph.decorative && self.glyph.accessible_name.is_none() {
            Some("IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）".to_owned())
        } else {
            None
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "icon-glyph"
    }
}

impl<M: Clone + 'static> From<IconGlyph> for Element<M> {
    /// 把低层图标元素作为无消息子树嵌入元素树：子元素为空，保留图标/尺寸/tone/语义属性。
    fn from(glyph: IconGlyph) -> Self {
        Self::from_node(IconGlyphNode { glyph })
    }
}

/// crate 内：从元素节点读取低层图标元素属性（供运行时 lowering/语义使用）。
#[must_use]
#[allow(dead_code)] // 运行时/语义接线后消费。
pub(crate) fn icon_glyph_of<M: Clone + 'static>(element: &Element<M>) -> Option<&IconGlyph> {
    element
        .node()
        .as_any()
        .downcast_ref::<IconGlyphNode>()
        .map(|node| &node.glyph)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::color::resolve;
    use crate::theme::Theme;

    use super::icon_gen;

    fn assets_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons")
    }

    fn repository_theme(profile: ThemeProfile) -> Theme {
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
            &adapter,
        );
        Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    #[test]
    fn closed_set_names_are_stable_unique_and_roundtrip() {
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
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "图标名必须唯一");
        for (index, icon) in Icon::ALL.into_iter().enumerate() {
            assert_eq!(icon.index(), index);
            assert_eq!(Icon::from_name(icon.name()), Some(icon));
            assert_eq!(icon.to_string(), icon.name());
        }
        assert_eq!(Icon::from_name("unknown"), None);
        assert_eq!(
            Icon::from_name("Check"),
            None,
            "名字区分大小写，只接受小写连字符名"
        );
    }

    #[test]
    fn generated_table_matches_sources_and_icon_order() {
        let generated = icon_gen::generate(&assets_dir()).expect("14 个图标源必须通过校验");
        assert_eq!(generated.icons.len(), Icon::ALL.len());
        for (entry, icon) in generated.icons.iter().zip(Icon::ALL) {
            assert_eq!(entry.name, icon.name());
            let geometry = icon_geometry(icon);
            assert_eq!(geometry.icon, icon);
            assert_eq!(geometry.ink_bounds.min_x, entry.ink_bounds.min_x);
            assert_eq!(geometry.ink_bounds.max_y, entry.ink_bounds.max_y);
        }
        // 生成物与源一致：构建期写入 OUT_DIR 的表必须等于此刻重新生成的结果（只读生成物不手改）。
        assert_eq!(generated_table(), icon_gen::render_table(&generated));
    }

    fn generated_table() -> &'static str {
        include_str!(concat!(env!("OUT_DIR"), "/icon_table.rs"))
    }

    #[test]
    fn geometry_constants_and_ink_bounds_keep_keyline_center() {
        assert_eq!(ICON_CANVAS, 24.0);
        assert_eq!(ICON_CONTENT_MIN, 2.0);
        assert_eq!(ICON_CONTENT_MAX, 22.0);
        assert_eq!(ICON_STROKE_WIDTH, 2.0);
        assert_eq!(ICON_CENTER, (12.0, 12.0));
        for icon in Icon::ALL {
            let geometry = icon_geometry(icon);
            assert_eq!(geometry.icon, icon);
            let bounds = geometry.ink_bounds;
            assert!(bounds.min_x >= ICON_CONTENT_MIN && bounds.max_x <= ICON_CONTENT_MAX);
            assert!(bounds.min_y >= ICON_CONTENT_MIN && bounds.max_y <= ICON_CONTENT_MAX);
            assert!((f64::midpoint(bounds.min_x, bounds.max_x) - 12.0).abs() < 1e-9);
            assert!((f64::midpoint(bounds.min_y, bounds.max_y) - 12.0).abs() < 1e-9);
        }
        // 圆形关键线：info/success/error 的描边圆 r=9（外缘直径 20）、圆心 (12,12)。
        for icon in [Icon::Info, Icon::Success, Icon::Error] {
            let geometry = icon_geometry(icon);
            assert!(
                geometry.shapes.iter().any(|shape| matches!(
                    shape,
                    IconShape::StrokeCircle { cx, cy, r }
                        if (*cx - 12.0).abs() < 1e-9
                            && (*cy - 12.0).abs() < 1e-9
                            && (*r - 9.0).abs() < 1e-9
                )),
                "{} 必须有直径 20 的圆形关键线",
                icon.name()
            );
            let bounds = geometry.ink_bounds;
            assert_eq!(
                (bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y),
                (2.0, 2.0, 22.0, 22.0)
            );
        }
        // warning 的三角形关键线落在 20×20 内容区内（外缘 [2,22]×[2,22]）。
        let warning = icon_geometry(Icon::Warning);
        assert!(warning.shapes.iter().any(|shape| matches!(
            shape,
            IconShape::StrokePath(commands) if commands.len() == 4 && matches!(commands[3], IconPathCommand::Close)
        )));
        let bounds = warning.ink_bounds;
        assert_eq!(
            (bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y),
            (2.0, 2.0, 22.0, 22.0)
        );
    }

    #[test]
    fn icon_sizes_map_to_tokens_and_resolve_dp_per_profile() {
        assert_eq!(IconSize::ALL.len(), 3);
        assert_eq!(IconSize::Sm.token().key(), "size.icon.sm");
        assert_eq!(IconSize::Md.token().key(), "size.icon.md");
        assert_eq!(IconSize::Lg.token().key(), "size.icon.lg");
        for profile in ThemeProfile::ALL {
            let theme = repository_theme(profile);
            let expected = [
                (IconSize::Sm, tokens::ICON_SM, 16.0),
                (IconSize::Md, tokens::ICON_MD, 20.0),
                (IconSize::Lg, tokens::ICON_LG, 24.0),
            ];
            for (size, token, initial) in expected {
                assert_eq!(size.token(), token);
                assert!(
                    (size.dp(&theme) - initial).abs() < 1e-9,
                    "{profile:?} {size:?}"
                );
                assert!((size.dp(&theme) - theme.snapshot().get(token).dp()).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn icon_tones_meet_contrast_on_canvas_and_surface_in_all_profiles() {
        // 状态/信息图标的单色 tint 使用语义前景色；必要图形对象在常规 profile 至少 3:1、
        // 高对比 profile 至少 4.5:1（color-surfaces.md §6）。这里用更严的 4.5:1 / 7:1 门槛核对。
        let tones = [
            tokens::TEXT_PRIMARY,
            tokens::TEXT_SECONDARY,
            tokens::TEXT_MUTED,
            tokens::TEXT_DANGER,
            tokens::DANGER_DEFAULT,
            tokens::INFO_DEFAULT,
            tokens::SUCCESS_DEFAULT,
            tokens::WARNING_DEFAULT,
        ];
        for profile in ThemeProfile::ALL {
            let theme = repository_theme(profile);
            let high = matches!(profile, ThemeProfile::LightHigh | ThemeProfile::DarkHigh);
            let threshold = if high { 7.0 } else { 4.5 };
            for background in [tokens::BG_CANVAS, tokens::BG_SURFACE] {
                let backdrop = resolve(theme.snapshot(), background);
                for tone in tones {
                    let foreground = resolve(theme.snapshot(), tone);
                    let ratio = crate::color::Srgb::contrast_ratio(foreground, backdrop);
                    assert!(
                        ratio >= threshold,
                        "{profile:?}：{} 在 {} 上对比度 {ratio:.2} < {threshold}（高对比={high}）",
                        tone.key(),
                        background.key()
                    );
                }
            }
        }
    }

    #[test]
    fn icon_glyph_element_keeps_semantic_attributes() {
        let glyph = IconGlyph::new(Icon::Close)
            .size(IconSize::Lg)
            .tone(TextTone::Danger)
            .accessible_name("关闭");
        let element: Element<()> = glyph.clone().into();
        element.validate().expect("信息性图标带名称合法");
        let read = icon_glyph_of(&element).expect("IconGlyph 节点可读取");
        assert_eq!(read.icon(), Icon::Close);
        assert_eq!(read.glyph_size(), IconSize::Lg);
        assert_eq!(read.glyph_tone(), TextTone::Danger);
        assert!(!read.is_decorative());
        assert_eq!(read.name().map(AccessibleName::as_str), Some("关闭"));
        // 默认装饰性：hidden，无名称。
        let default: Element<()> = IconGlyph::new(Icon::Check).into();
        default.validate().expect("装饰性图标合法");
        let read = icon_glyph_of(&default).expect("IconGlyph 节点可读取");
        assert!(read.is_decorative());
        assert!(read.name().is_none());
        assert_eq!(read.glyph_size(), IconSize::Md);
        assert_eq!(read.glyph_tone(), TextTone::Primary);
        // 声明为信息性但缺名称是静态诊断（信息图标必须有名称）。
        let missing: Element<()> = IconGlyph::new(Icon::Info).decorative(false).into();
        let error = missing.validate().expect_err("缺名称的信息性图标必须报错");
        assert!(error.message().contains("IconGlyph"));
        assert!(error.message().contains("accessible_name"));
    }
}
