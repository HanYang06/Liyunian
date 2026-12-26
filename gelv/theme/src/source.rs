//! 主题源封装：读取原始条目供角色与改名残留扫描，并能构造挂载进 `TokenStore` 的 `SourceToken`。
//!
//! `gelv-token` 的 `SourceToken` 不公开适配器读取入口，而主题工具必须在预热前扫描原始条目做
//! 角色清单、存在性与改名残留检查。因此这里同时保留源标识、位置和适配器：原始扫描走
//! [`ThemeSource::read`]，进入 `TokenStore` 时再用 [`ThemeSource::source_token`] 构造标准
//! `SourceToken`，引用的合法性、前向/后向解析、环与类型错误仍完全由 `TokenStore::prepare` 判定。

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use gelv_token::{
    AdapterError, CssAdapter, JsonAdapter, KvAdapter, KvBatch, SourceLocation, SourceToken,
    TomlAdapter,
};

/// 一份主题 KV 源（共享 base 或某一个 profile）。
///
/// 句柄只控制「哪份源、什么位置、用哪个适配器、在主题里排第几」，不携带设计语义。
/// CSS 适配器就绪后，把适配器实现以 `Arc<dyn KvAdapter>` 传给 [`ThemeSource::new`] 即可接入真实主题文件。
#[derive(Clone)]
pub struct ThemeSource {
    // 稳定源标识，用于诊断与挂载顺序。
    id: String,
    // 源位置：文件或内嵌文本，由适配器解释。
    location: SourceLocation,
    // 读取该源格式的适配器；允许调用方注入 CSS 等其它适配器。
    adapter: Arc<dyn KvAdapter>,
}

impl ThemeSource {
    /// 用源标识、位置和适配器创建一份主题源。
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        location: SourceLocation,
        adapter: Arc<dyn KvAdapter>,
    ) -> Self {
        Self {
            id: id.into(),
            location,
            adapter,
        }
    }

    /// 创建以受限 CSS 自定义属性方言（规范主题格式）为内容的主题源。
    #[must_use]
    pub fn css(id: impl Into<String>, location: SourceLocation) -> Self {
        Self::new(id, location, Arc::new(CssAdapter))
    }

    /// 创建以内嵌 CSS 文本为内容的主题源。
    #[must_use]
    pub fn css_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::css(id, SourceLocation::inline(name, content))
    }

    /// 创建以规范主题 CSS 文件为内容的主题源。
    #[must_use]
    pub fn css_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::css(id, SourceLocation::file(path))
    }

    /// 创建以内嵌 JSON 文本为内容的主题源，主要用于测试与内嵌主题。
    #[must_use]
    pub fn json_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::new(
            id,
            SourceLocation::inline(name, content),
            Arc::new(JsonAdapter),
        )
    }

    /// 创建以内嵌 TOML 文本为内容的主题源，主要用于测试与内嵌主题。
    #[must_use]
    pub fn toml_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::new(
            id,
            SourceLocation::inline(name, content),
            Arc::new(TomlAdapter),
        )
    }

    /// 创建以 JSON 文件为内容的主题源。
    #[must_use]
    pub fn json_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::new(id, SourceLocation::file(path), Arc::new(JsonAdapter))
    }

    /// 创建以 TOML 文件为内容的主题源。
    #[must_use]
    pub fn toml_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::new(id, SourceLocation::file(path), Arc::new(TomlAdapter))
    }

    /// 用于诊断和挂载顺序的稳定源标识。
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 适配器读取的位置。
    #[must_use]
    pub fn location(&self) -> &SourceLocation {
        &self.location
    }

    /// 用同一标识、位置和适配器构造可挂载进 `TokenStore` 的 `SourceToken`。
    #[must_use]
    pub fn source_token(&self) -> SourceToken {
        SourceToken::new(
            self.id.clone(),
            self.location.clone(),
            Arc::clone(&self.adapter),
        )
    }

    /// 通过适配器读取原始条目批次，供角色与改名残留扫描使用。
    ///
    /// # Errors
    ///
    /// 源不可读或不能解析为该格式的原始 token 条目时返回 [`AdapterError`]。
    pub fn read(&self) -> Result<KvBatch, AdapterError> {
        self.adapter.read(&self.location)
    }
}

impl fmt::Debug for ThemeSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ThemeSource")
            .field("id", &self.id)
            .field("location", &self.location)
            .finish_non_exhaustive()
    }
}
