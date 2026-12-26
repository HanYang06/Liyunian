//! 主题准备的错误模型：每个失败阶段带结构化报告，绝不返回半套主题。

use std::fmt;

use gelv_token::TokenError;

use crate::contrast::ContrastReport;
use crate::profile::ThemeProfile;
use crate::reference::ReferenceReport;
use crate::role::RoleReport;
use crate::semantics::SemanticsReport;

/// 主题准备失败的分类错误。
///
/// 各阶段按顺序执行：源读取 → 角色清单 → 引用残留 → `TokenStore::prepare` → 语义规则 → 对比度检查。
/// 任何阶段失败都带结构化报告；失败的主题不会以半成品快照返回。
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeError {
    /// 该 profile 没有配置主题源。
    MissingProfile(ThemeProfile),
    /// 读取主题源失败：源不可读，或适配器不能解析该源。
    Source {
        /// 读取失败的源标识。
        source: String,
        /// 适配器给出的失败说明。
        message: String,
        /// 适配器能给出的位置（行、列或字节范围）。
        position: Option<String>,
    },
    /// 角色清单检查失败：缺角色、profile 没有各自声明配色角色、未登记角色或保留键。
    Roles(RoleReport),
    /// 改名残留检查失败：有引用指向角色清单之外的目标。
    References(ReferenceReport),
    /// `TokenStore::prepare` 失败：引用缺失/非法/成环、类型不符、同源重复 key 等，原样保留其错误。
    Token(TokenError),
    /// 语义规则检查失败：elevation 的 surface/border/阴影角色配对与层数、`type.*` 的 `font_family` 引用；
    /// 报告带角色 key、字段路径与规则分类，不并入角色清单报告。
    Semantics(SemanticsReport),
    /// 对比度检查未通过；报告包含全部检查结果，失败项可通过 `ContrastReport::failures` 取出。
    Contrast(ContrastReport),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingProfile(profile) => {
                write!(
                    formatter,
                    "theme profile `{profile}` has no configured source"
                )
            }
            Self::Source {
                source,
                message,
                position,
            } => {
                write!(formatter, "cannot read theme source `{source}`: {message}")?;
                if let Some(position) = position {
                    write!(formatter, " at {position}")?;
                }
                Ok(())
            }
            Self::Roles(report) => write!(formatter, "{report}"),
            Self::References(report) => write!(formatter, "{report}"),
            Self::Token(error) => write!(formatter, "token prepare failed: {error}"),
            Self::Semantics(report) => write!(formatter, "{report}"),
            Self::Contrast(report) => write!(formatter, "{report}"),
        }
    }
}

impl std::error::Error for ThemeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Token(error) => Some(error),
            Self::Roles(report) => Some(report),
            Self::References(report) => Some(report),
            Self::Semantics(report) => Some(report),
            Self::Contrast(report) => Some(report),
            Self::MissingProfile(_) | Self::Source { .. } => None,
        }
    }
}
