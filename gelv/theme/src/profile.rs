//! 主题 profile：颜色模式与对比度两个轴，以及 v0 的四个 profile。
//!
//! `theme-metrics.md` §2 规定 v0 主题由「颜色模式（light / dark）」与「对比度（normal / high）」
//! 两条轴组成，得到 light、dark、light-high、dark-high 四个 profile。每个 profile 是一份独立预热
//! 的整快照，不允许缺角色时回退到另一个 profile。

use std::fmt;

/// 颜色模式轴：亮色或暗色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorMode {
    /// 亮色模式。
    Light,
    /// 暗色模式。
    Dark,
}

impl ColorMode {
    /// 导出清单与诊断中使用的稳定小写名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// 对比度轴：常规或高对比。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContrastLevel {
    /// 常规对比度。
    Normal,
    /// 高对比度，使用更高的对比门槛。
    High,
}

impl ContrastLevel {
    /// 导出清单与诊断中使用的稳定小写名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::High => "high",
        }
    }
}

/// v0 的主题 profile：颜色模式 × 对比度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThemeProfile {
    /// 亮色 · 常规对比度。
    Light,
    /// 暗色 · 常规对比度。
    Dark,
    /// 亮色 · 高对比度。
    LightHigh,
    /// 暗色 · 高对比度。
    DarkHigh,
}

impl ThemeProfile {
    /// 四个 profile，按稳定顺序排列；清单元数据与检查输出也按这个顺序。
    pub const ALL: [Self; 4] = [Self::Light, Self::Dark, Self::LightHigh, Self::DarkHigh];

    /// 稳定名称，同时对应 `themes/<名称>.css` 的文件名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::LightHigh => "light-high",
            Self::DarkHigh => "dark-high",
        }
    }

    /// 按稳定名称查找 profile；未知名称返回 `None`。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.name() == name)
    }

    /// 本 profile 的颜色模式。
    #[must_use]
    pub const fn color_mode(self) -> ColorMode {
        match self {
            Self::Light | Self::LightHigh => ColorMode::Light,
            Self::Dark | Self::DarkHigh => ColorMode::Dark,
        }
    }

    /// 本 profile 的对比度档位。
    #[must_use]
    pub const fn contrast(self) -> ContrastLevel {
        match self {
            Self::Light | Self::Dark => ContrastLevel::Normal,
            Self::LightHigh | Self::DarkHigh => ContrastLevel::High,
        }
    }
}

impl fmt::Display for ThemeProfile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
