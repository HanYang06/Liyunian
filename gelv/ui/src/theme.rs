//! 主题输入：已预热 `ThemeSnapshot` 的封口包装。
//!
//! 主题永远显式传入：没有全局可变主题，也没有“当前主题”静态变量。切换主题等于换一份
//! 已预热的 [`Theme`] 交给宿主或测试（见 [ui-foundation.md](../../../docs/design/liyunian-gelv/ui-foundation.md) §2.5）。
//! 主题来源是真实的 [`ThemeBundle`]（`themes/base.css` + profile）；本模块只封装已经准备好的快照。

use std::sync::Arc;

use gelv_theme::{PreparedTheme, ThemeBundle, ThemeError, ThemeProfile};
use gelv_token::ThemeSnapshot;

/// 一个 profile 的已预热主题快照。
///
/// 内部共享快照（`Arc`），克隆很便宜，方便同时交给宿主与测试而不复制值；`Theme` 本身不可变。
#[derive(Clone)]
pub struct Theme {
    profile: ThemeProfile,
    snapshot: Arc<ThemeSnapshot>,
}

impl Theme {
    /// 从已经通过全部检查的 [`PreparedTheme`] 构造主题，丢弃清单与报告只保留快照。
    #[must_use]
    pub fn from_prepared(prepared: PreparedTheme) -> Self {
        let profile = prepared.profile();
        Self {
            profile,
            snapshot: Arc::new(prepared.into_snapshot()),
        }
    }

    /// 用真实的 [`ThemeBundle`] 准备指定 profile 并封装为主题。
    ///
    /// 角色清单、引用残留、类型化预热、语义规则与对比度检查全部由 `gelv-theme` 完成；
    /// 任何一步失败都返回 [`ThemeError`]，不会得到半成品主题。
    ///
    /// # Errors
    ///
    /// 透传 `gelv_theme::ThemeError`（缺角色、类型不符、对比度不达标等）。
    pub fn prepare(bundle: &ThemeBundle, profile: ThemeProfile) -> Result<Self, ThemeError> {
        let prepared = bundle.prepare(profile)?;
        Ok(Self::from_prepared(prepared))
    }

    /// 这份主题的 profile。
    #[must_use]
    pub fn profile(&self) -> ThemeProfile {
        self.profile
    }

    /// 已预热的快照；只读，渲染期间不读文件、不做字符串查找。
    #[must_use]
    pub fn snapshot(&self) -> &ThemeSnapshot {
        &self.snapshot
    }
}

impl std::fmt::Debug for Theme {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Theme")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}
