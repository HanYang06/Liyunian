//! 陈列室场景枚举：分节、四主题、四缩放与确定性矩阵。
//!
//! `GalleryScene` 是「在哪个 profile、哪个有效缩放（确定性测试用）或应用缩放、哪个分节」的纯值描述；
//! 应用窗口与基线测试都用它命名用例（`<profile>-<scale>` 与 `section-<section>-<profile>-<scale>`）。

use gelv_theme::ThemeProfile;
use gelv_ui::ReducedMotion;

/// 陈列室分节（与应用内导航标签一一对应，顺序即标签栏顺序）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionId {
    /// 概览：组件总览（也是四主题 × 四缩放矩阵的截图页）。
    Overview,
    /// 颜色角色浏览（42 个颜色 token 的色块与 key）。
    Colors,
    /// 排版角色与度量刻度（间距/尺寸/圆角/线宽/抬升/层级等）。
    Typography,
    /// 按钮与图标按钮（变体 × 尺寸 × 状态 × 槽位）。
    Actions,
    /// 展示组件（Text tone/换行、14 图标 × 3 档、Badge、Divider、Surface）。
    Display,
    /// 输入组件（TextField/TextArea 文本输入、Select、Checkbox、Switch、RadioGroup 与字段框架）。
    Inputs,
    /// 组织与集合（ListRow、Tabs、ScrollArea、VirtualList、SplitPane）。
    Collections,
    /// 媒体（Image：Loaded / Error / decorative / fit / radius）。
    Media,
    /// 反馈（Spinner / Progress / Tooltip / Popover / Menu / Dialog / ToastHost）。
    Feedback,
    /// 操作指南：键盘、焦点顺序、四主题 × 四缩放矩阵与减少动态效果说明。
    Guide,
    /// 待补清单：未覆盖项与已知边界（ToastHost 非 Send、Image Loading 不固定帧、真实 UIA/读屏门禁、键盘覆盖边界等）。
    Pending,
}

impl SectionId {
    /// 全部分节（导航顺序）。
    pub const ALL: [Self; 11] = [
        Self::Overview,
        Self::Colors,
        Self::Typography,
        Self::Actions,
        Self::Display,
        Self::Inputs,
        Self::Collections,
        Self::Media,
        Self::Feedback,
        Self::Guide,
        Self::Pending,
    ];

    /// 导航标签上的短中文名。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "概览",
            Self::Colors => "颜色",
            Self::Typography => "排版",
            Self::Actions => "操作",
            Self::Display => "展示",
            Self::Inputs => "输入",
            Self::Collections => "集合",
            Self::Media => "媒体",
            Self::Feedback => "反馈",
            Self::Guide => "指南",
            Self::Pending => "待补",
        }
    }

    /// 稳定的英文场景名（CLI `--section` 与基线文件名用）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Colors => "colors",
            Self::Typography => "typography",
            Self::Actions => "actions",
            Self::Display => "display",
            Self::Inputs => "inputs",
            Self::Collections => "collections",
            Self::Media => "media",
            Self::Feedback => "feedback",
            Self::Guide => "guide",
            Self::Pending => "pending",
        }
    }

    /// 由场景名反查分节。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.name() == name)
    }
}

/// 四档缩放（100% / 125% / 150% / 200%）。
///
/// 确定性场景里它作为 `ViewSession` 的有效 `UiScale`（1.0 / 1.25 / 1.5 / 2.0）；应用入口里它作为
/// `ViewHost::with_app_scale` 的应用缩放（再乘系统 DPI；系统 DPI 为 100% 时两者一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GalleryScale {
    /// 100%：`UiScale = 1.0`。
    P100,
    /// 125%：`UiScale = 1.25`。
    P125,
    /// 150%：`UiScale = 1.5`。
    P150,
    /// 200%：`UiScale = 2.0`。
    P200,
}

impl GalleryScale {
    /// 四档缩放（由小到大）。
    pub const ALL: [Self; 4] = [Self::P100, Self::P125, Self::P150, Self::P200];

    /// 缩放倍数（有效 UiScale / 应用缩放）。
    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Self::P100 => 1.0,
            Self::P125 => 1.25,
            Self::P150 => 1.5,
            Self::P200 => 2.0,
        }
    }

    /// 百分比整数（100/125/150/200）。
    #[must_use]
    pub const fn percent(self) -> u16 {
        match self {
            Self::P100 => 100,
            Self::P125 => 125,
            Self::P150 => 150,
            Self::P200 => 200,
        }
    }

    /// 稳定的英文场景名（`100`/`125`/`150`/`200`）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::P100 => "100",
            Self::P125 => "125",
            Self::P150 => "150",
            Self::P200 => "200",
        }
    }

    /// 由场景名反查缩放档。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scale| scale.name() == name)
    }
}

/// 一个陈列室场景：主题 profile × 缩放档 × 分节（减少动态效果单独作为入口选项/测试注入）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GalleryScene {
    /// 主题 profile。
    pub profile: ThemeProfile,
    /// 缩放档。
    pub scale: GalleryScale,
    /// 分节。
    pub section: SectionId,
}

impl GalleryScene {
    /// 用 profile、缩放档与分节构造场景。
    #[must_use]
    pub const fn new(profile: ThemeProfile, scale: GalleryScale, section: SectionId) -> Self {
        Self {
            profile,
            scale,
            section,
        }
    }

    /// 同一场景换分节。
    #[must_use]
    pub const fn with_section(self, section: SectionId) -> Self {
        Self { section, ..self }
    }

    /// 稳定的用例名（`<profile>-<scale>`，矩阵基线用）。
    #[must_use]
    pub fn cell_name(&self) -> String {
        format!("{}-{}", self.profile.name(), self.scale.name())
    }

    /// 分节用例名（`section-<section>-<profile>-<scale>`，分节基线用）。
    #[must_use]
    pub fn section_case_name(&self) -> String {
        format!(
            "section-{}-{}-{}",
            self.section.name(),
            self.profile.name(),
            self.scale.name()
        )
    }
}

/// 四主题枚举（`ThemeProfile` 全部取值）。
pub const PROFILES: [ThemeProfile; 4] = [
    ThemeProfile::Light,
    ThemeProfile::Dark,
    ThemeProfile::LightHigh,
    ThemeProfile::DarkHigh,
];

/// 场景矩阵：四主题 × 四缩放 × 概览页（16 个 cell，截图/几何/语义基线逐 cell 覆盖）。
#[must_use]
pub fn scene_matrix() -> Vec<GalleryScene> {
    let mut scenes = Vec::with_capacity(16);
    for profile in PROFILES {
        for scale in GalleryScale::ALL {
            scenes.push(GalleryScene::new(profile, scale, SectionId::Overview));
        }
    }
    scenes
}

/// 分节场景：Light @ 100% 的全部分节（分节基线依次捕获）。
#[must_use]
pub fn section_scenes() -> Vec<GalleryScene> {
    SectionId::ALL
        .into_iter()
        .map(|section| GalleryScene::new(ThemeProfile::Light, GalleryScale::P100, section))
        .collect()
}

/// profile 的中文显示名。
#[must_use]
pub fn profile_label(profile: ThemeProfile) -> &'static str {
    match profile.name() {
        "light" => "浅色",
        "dark" => "深色",
        "light-high" => "浅色高对比",
        "dark-high" => "深色高对比",
        _ => "主题",
    }
}

/// 减少动态效果的中文显示名。
#[must_use]
pub const fn reduced_motion_label(reduced: ReducedMotion) -> &'static str {
    match reduced {
        ReducedMotion::Reduced => "减少动态效果",
        ReducedMotion::Full => "完整动态效果",
    }
}
