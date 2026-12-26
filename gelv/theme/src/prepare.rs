//! 主题加载 prepare 入口：把 base 与 profile 源变成可用的快照、清单与检查报告。
//!
//! 流程固定为：读取并合并原始条目 → 角色清单检查 → 引用残留检查 → `TokenStore::prepare`
//! （类型化预热，引用合法性/环/类型以它为准）→ 从快照导出清单 → 对比度矩阵检查。
//! 任一阶段失败都返回带结构化报告的错误，不返回半成品。

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use gelv_token::{
    Color, Duration, Easing, FontFamily, KvAdapter, Length, Number, SourceLocation, ThemeSnapshot,
    Token, TokenStore,
};
use serde_json::{Map, Value, json};

use crate::contrast::{self, ContrastPolicy, ContrastReport};
use crate::error::ThemeError;
use crate::manifest::TokenManifest;
use crate::profile::ThemeProfile;
use crate::raw::RawTheme;
use crate::reference::{self, ReferenceReport};
use crate::role::{self, Role, RoleInventory, RoleKind};
use crate::source::ThemeSource;

/// 一套主题输入：一份共享 base 源与四个 profile 源。
///
/// base 先挂载、profile 后挂载，后挂载的同名 key 覆盖先挂载的；角色清单默认是
/// [`RoleInventory::standard`]，对比度策略默认是 [`ContrastPolicy::wcag`]。
#[derive(Clone)]
pub struct ThemeBundle {
    // 共享 base 源：度量、动效、排版、抬升等非配色角色。
    base: ThemeSource,
    // 四个 profile 源；配色角色必须在每个 profile 源里各自完整声明。
    profiles: BTreeMap<ThemeProfile, ThemeSource>,
    // 必需角色清单，默认是设计文档完整清单。
    inventory: RoleInventory,
    // 对比度门槛策略。
    contrast: ContrastPolicy,
}

impl ThemeBundle {
    /// 用共享 base 源创建空的主题输入；随后用 [`with_profile`](Self::with_profile) 挂上 profile 源。
    #[must_use]
    pub fn new(base: ThemeSource) -> Self {
        Self {
            base,
            profiles: BTreeMap::new(),
            inventory: RoleInventory::standard(),
            contrast: ContrastPolicy::wcag(),
        }
    }

    /// 挂上（或替换）某个 profile 的主题源，返回新输入。
    #[must_use]
    pub fn with_profile(mut self, profile: ThemeProfile, source: ThemeSource) -> Self {
        self.profiles.insert(profile, source);
        self
    }

    /// 按 `themes/` 目录约定装配主题输入：`base.css` 加四个 `<profile>.css`。
    ///
    /// 文件名是规范主题格式（受限 CSS 自定义属性方言）的约定，与仓库 `themes/` 的布局一致：
    /// `base.css`、`light.css`、`dark.css`、`light-high.css`、`dark-high.css`。`adapter` 负责解释这些
    /// `.css` 文件的内容；等 `gelv-token` 的 CSS 适配器合并后传入它即可加载真实主题文件。
    /// 文件缺失、格式错误、角色与对比度问题都由 [`prepare`](Self::prepare) /
    /// [`prepare_all`](Self::prepare_all) 统一报告。
    #[must_use]
    pub fn from_theme_dir(directory: impl AsRef<Path>, adapter: &Arc<dyn KvAdapter>) -> Self {
        let directory = directory.as_ref();
        // 源标识取文件名（不含扩展名），与 `ThemeProfile::name` 一致，便于诊断。
        let source = |name: &str| {
            let path = directory.join(format!("{name}.css"));
            ThemeSource::new(name, SourceLocation::file(path), Arc::clone(adapter))
        };
        let mut bundle = Self::new(source("base"));
        for profile in ThemeProfile::ALL {
            bundle = bundle.with_profile(profile, source(profile.name()));
        }
        bundle
    }
    /// 替换必需角色清单（例如通过 `try_with_extra` 登记了新角色）。
    #[must_use]
    pub fn with_inventory(mut self, inventory: RoleInventory) -> Self {
        self.inventory = inventory;
        self
    }

    /// 替换对比度门槛策略。
    #[must_use]
    pub fn with_contrast_policy(mut self, policy: ContrastPolicy) -> Self {
        self.contrast = policy;
        self
    }

    /// 共享 base 源。
    #[must_use]
    pub fn base(&self) -> &ThemeSource {
        &self.base
    }

    /// 某个 profile 的源；未配置时为 `None`。
    #[must_use]
    pub fn profile_source(&self, profile: ThemeProfile) -> Option<&ThemeSource> {
        self.profiles.get(&profile)
    }

    /// 当前使用的必需角色清单。
    #[must_use]
    pub fn inventory(&self) -> &RoleInventory {
        &self.inventory
    }

    /// 准备一个 profile：角色检查、引用残留检查、`TokenStore` 预热、清单导出与对比度检查。
    ///
    /// # Errors
    ///
    /// - 该 profile 没有配置源：[`ThemeError::MissingProfile`]；
    /// - 源不可读或格式无法解析：[`ThemeError::Source`]；
    /// - 缺角色、profile 没有各自声明配色角色、未登记角色或出现保留键：[`ThemeError::Roles`]；
    /// - 引用目标不在角色清单里（改名残留）：[`ThemeError::References`]；
    /// - 引用缺失/非法/成环、类型不符等 `TokenStore::prepare` 错误：[`ThemeError::Token`]；
    /// - 对比度矩阵有不通过项：[`ThemeError::Contrast`]（报告包含全部检查）。
    pub fn prepare(&self, profile: ThemeProfile) -> Result<PreparedTheme, ThemeError> {
        let profile_source = self
            .profiles
            .get(&profile)
            .ok_or(ThemeError::MissingProfile(profile))?;
        // 原始层：合并 base 与 profile 的条目，只做角色清单与改名残留扫描，不做引用解析或类型转换。
        let raw = RawTheme::read(&self.base, profile_source)?;
        let role_report = role::check_roles(&raw, &self.inventory, profile);
        if !role_report.is_ok() {
            return Err(ThemeError::Roles(role_report));
        }
        let reference_report = reference::scan_references(&raw.entries, &self.inventory);
        if !reference_report.is_ok() {
            return Err(ThemeError::References(reference_report));
        }
        // 类型化预热：把 base 与 profile 的 `SourceToken` 列表挂进 `TokenStore`，由 token 运行时
        // 判定引用合法性、前向/后向解析、环与类型错误，并缓存转换结果。
        let sources = [self.base.source_token(), profile_source.source_token()];
        let mut store = TokenStore::new();
        for source in &sources {
            store = store.mount(source.clone());
        }
        for role in self.inventory.iter() {
            store = demand_role(store, role);
        }
        let snapshot = store.prepare().map_err(ThemeError::Token)?;
        // 导出清单只能来自已预热快照。
        let manifest = TokenManifest::build(profile, &self.inventory, &snapshot);
        // 对比度矩阵：按 profile 的对比度档位取门槛。
        let thresholds = self.contrast.thresholds(profile.contrast());
        let contrast_report = contrast::evaluate(profile, &snapshot, thresholds, &self.inventory);
        if !contrast_report.is_ok() {
            return Err(ThemeError::Contrast(contrast_report));
        }
        Ok(PreparedTheme {
            profile,
            snapshot,
            manifest,
            references: reference_report,
            contrast: contrast_report,
        })
    }

    /// 准备全部四个 profile，按 [`ThemeProfile::ALL`] 的顺序返回主题目录。
    ///
    /// # Errors
    ///
    /// 任一 profile 缺少源或准备失败时返回对应错误；不会返回部分目录。
    pub fn prepare_all(&self) -> Result<ThemeCatalog, ThemeError> {
        let mut themes = BTreeMap::new();
        for profile in ThemeProfile::ALL {
            themes.insert(profile, self.prepare(profile)?);
        }
        Ok(ThemeCatalog { themes })
    }
}

impl fmt::Debug for ThemeBundle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ThemeBundle")
            .field("base", &self.base)
            .field("profiles", &self.profiles.keys().collect::<Vec<_>>())
            .field("roles", &self.inventory.len())
            .finish_non_exhaustive()
    }
}

/// 已准备好的单个 profile：快照、导出清单与通过的检查报告。
#[derive(Debug, Clone)]
pub struct PreparedTheme {
    // 所属 profile。
    profile: ThemeProfile,
    // 不可变、已预热的主题快照；组件与页面通过它取值。
    snapshot: ThemeSnapshot,
    // 来自快照的 token 值清单。
    manifest: TokenManifest,
    // 通过的改名残留检查报告（含扫描过的引用数）。
    references: ReferenceReport,
    // 通过的对比度检查报告（含全部测量结果）。
    contrast: ContrastReport,
}

impl PreparedTheme {
    /// 所属 profile。
    #[must_use]
    pub const fn profile(&self) -> ThemeProfile {
        self.profile
    }

    /// 已预热快照；`snapshot.get(handle)` 读取类型化值。
    #[must_use]
    pub const fn snapshot(&self) -> &ThemeSnapshot {
        &self.snapshot
    }

    /// 从快照导出的 token 值清单。
    #[must_use]
    pub const fn manifest(&self) -> &TokenManifest {
        &self.manifest
    }

    /// 通过了的引用残留检查报告。
    #[must_use]
    pub const fn reference_report(&self) -> &ReferenceReport {
        &self.references
    }

    /// 通过了的对比度检查报告。
    #[must_use]
    pub const fn contrast_report(&self) -> &ContrastReport {
        &self.contrast
    }

    /// 取出快照，丢弃清单与报告。
    #[must_use]
    pub fn into_snapshot(self) -> ThemeSnapshot {
        self.snapshot
    }
}

/// 四个 profile 都已准备好的主题目录，供陈列室与擂台整体导出。
#[derive(Debug, Clone)]
pub struct ThemeCatalog {
    // 四个 profile 的已准备主题，按 ThemeProfile 顺序存储。
    themes: BTreeMap<ThemeProfile, PreparedTheme>,
}

impl ThemeCatalog {
    /// 取某个 profile 的已准备主题。
    #[must_use]
    pub fn get(&self, profile: ThemeProfile) -> Option<&PreparedTheme> {
        self.themes.get(&profile)
    }

    /// 按 [`ThemeProfile::ALL`] 的顺序遍历四个已准备主题。
    pub fn iter(&self) -> impl Iterator<Item = &PreparedTheme> {
        ThemeProfile::ALL
            .into_iter()
            .filter_map(|profile| self.themes.get(&profile))
    }

    /// 导出为 JSON 值：`{ schema, schema_version, themes: [四个清单] }`，顺序为 [`ThemeProfile::ALL`]。
    #[must_use]
    pub fn to_json(&self) -> Value {
        let themes: Vec<Value> = self.iter().map(|theme| theme.manifest.to_json()).collect();
        let mut root = Map::new();
        root.insert("schema".to_owned(), json!("gelv.theme.catalog"));
        root.insert("schema_version".to_owned(), json!(1));
        root.insert("themes".to_owned(), Value::Array(themes));
        Value::Object(root)
    }

    /// 导出为两空格缩进的 JSON 文本。
    #[must_use]
    pub fn to_json_pretty(&self) -> String {
        let value = self.to_json();
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())
    }

    /// 导出为单行紧凑 JSON 文本。
    #[must_use]
    pub fn to_json_compact(&self) -> String {
        self.to_json().to_string()
    }
}

/// 把角色清单里已有的转换器登记为 `TokenStore` 的需求；复合角色等待 M1.5 类型接入。
fn demand_role(store: TokenStore, role: &Role) -> TokenStore {
    match role.kind() {
        RoleKind::Color => store.require(Token::<Color>::new(role.key())),
        RoleKind::Length => store.require(Token::<Length>::new(role.key())),
        RoleKind::Number => store.require(Token::<Number>::new(role.key())),
        RoleKind::Duration => store.require(Token::<Duration>::new(role.key())),
        RoleKind::Easing => store.require(Token::<Easing>::new(role.key())),
        RoleKind::FontFamily => store.require(Token::<FontFamily>::new(role.key())),
        // 复合类型（FontStack、TextStyle、Elevation）还没有 TokenValue 实现；
        // 等 M1.5 合并后在这里登记对应句柄，清单导出与校验会自动跟上。
        RoleKind::FontStack | RoleKind::TextStyle | RoleKind::Elevation => store,
    }
}
