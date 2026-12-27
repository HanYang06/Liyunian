//! 陈列室应用入口的命令行参数解析、帮助与场景清单文本。

use gelv_theme::ThemeProfile;
use gelv_ui::ReducedMotion;

use crate::scene::{GalleryScale, SectionId, scene_matrix, section_scenes};

/// 命令行选项（`cargo run -p gelv-gallery -- …`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryCli {
    /// 主题 profile（`--profile light|dark|light-high|dark-high`，默认 light）。
    pub profile: ThemeProfile,
    /// 应用缩放档（`--scale 100|125|150|200`，默认 100）；宿主创建时乘系统 DPI。
    pub app_scale: GalleryScale,
    /// 初始分节（`--section <name>`，默认 overview）。
    pub section: SectionId,
    /// 减少动态效果（`--reduced-motion reduced|full`，默认 reduced）。
    pub reduced_motion: ReducedMotion,
    /// 只打印场景清单（`--list`）。
    pub list: bool,
    /// 只打印帮助（`--help` / `-h`）。
    pub help: bool,
}

impl Default for GalleryCli {
    fn default() -> Self {
        Self {
            profile: ThemeProfile::Light,
            app_scale: GalleryScale::P100,
            section: SectionId::Overview,
            reduced_motion: ReducedMotion::Reduced,
            list: false,
            help: false,
        }
    }
}

impl GalleryCli {
    /// 解析参数（不含程序名）。
    ///
    /// # Errors
    ///
    /// 缺少取值、未知 profile/缩放/分节/动态效果或未知参数时返回中文错误。
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cli = Self::default();
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--profile" => {
                    let value = iter.next().ok_or_else(|| "--profile 缺少取值".to_owned())?;
                    cli.profile = ThemeProfile::from_name(&value).ok_or_else(|| {
                        format!(
                            "未知 profile `{value}`（可选 light / dark / light-high / dark-high）"
                        )
                    })?;
                }
                "--scale" => {
                    let value = iter.next().ok_or_else(|| "--scale 缺少取值".to_owned())?;
                    cli.app_scale = GalleryScale::from_name(&value).ok_or_else(|| {
                        format!("未知缩放 `{value}`（可选 100 / 125 / 150 / 200）")
                    })?;
                }
                "--section" => {
                    let value = iter.next().ok_or_else(|| "--section 缺少取值".to_owned())?;
                    cli.section = SectionId::from_name(&value)
                        .ok_or_else(|| format!("未知分节 `{value}`（用 --list 查看分节名）"))?;
                }
                "--reduced-motion" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "--reduced-motion 缺少取值".to_owned())?;
                    cli.reduced_motion = match value.as_str() {
                        "reduced" => ReducedMotion::Reduced,
                        "full" => ReducedMotion::Full,
                        other => {
                            return Err(format!(
                                "未知减少动态效果 `{other}`（可选 reduced / full）"
                            ));
                        }
                    };
                }
                "--list" => cli.list = true,
                "--help" | "-h" => cli.help = true,
                other => return Err(format!("未知参数 `{other}`；用 --help 查看用法")),
            }
        }
        Ok(cli)
    }
}

/// 应用用法帮助文本。
#[must_use]
pub fn help_text() -> String {
    [
        "格律组件陈列室（gelv-gallery）",
        "",
        "用法：cargo run -p gelv-gallery -- [选项]",
        "",
        "选项：",
        "  --profile <light|dark|light-high|dark-high>  主题 profile（默认 light）",
        "  --scale <100|125|150|200>                    应用缩放（默认 100；宿主创建时乘系统 DPI）",
        "  --section <name>                             初始分节（默认 overview）",
        "  --reduced-motion <reduced|full>              减少动态效果（默认 reduced）",
        "  --list                                       打印分节与 4×4 场景矩阵后退出",
        "  --help, -h                                   打印本帮助",
        "",
        "窗口内：点击/键盘操作导航标签切换分节（Tabs：←/→ 与 Home/End 切换，Enter/Space 激活控件）；",
        "主题与缩放由宿主创建时注入，切换 profile/缩放即用新参数重开窗口（分场会话）。",
    ]
    .join("\n")
}

/// 分节与场景矩阵清单（`--list` 与 README 对照用；确定性输出）。
#[must_use]
pub fn listing_text() -> String {
    let mut lines = vec!["分节（顺序即导航标签顺序）：".to_owned()];
    for section in SectionId::ALL {
        lines.push(format!("  {:<12} {}", section.name(), section.label()));
    }
    lines.push(String::new());
    lines.push("场景矩阵（四主题 × 四缩放 × 概览页，共 16 个 cell）：".to_owned());
    for scene in scene_matrix() {
        lines.push(format!("  {}", scene.cell_name()));
    }
    lines.push(String::new());
    lines.push("分节基线场景（Light @ 100% 的全部分节）：".to_owned());
    for scene in section_scenes() {
        lines.push(format!("  {}", scene.section_case_name()));
    }
    lines.join("\n")
}
