//! 合并后的原始条目表（crate 内部）：角色与改名残留扫描的输入。
//!
//! 这里只做「按挂载顺序把 base 与 profile 的条目并起来」这一件事，不做引用解析、环检测或类型转换；
//! 那些语义只属于 `TokenStore`。

use std::collections::{BTreeMap, BTreeSet};

use gelv_token::RawValue;

use crate::error::ThemeError;
use crate::profile::ThemeProfile;
use crate::source::ThemeSource;

/// 合并后的一条原始条目：值与声明它的源标识。
pub(crate) struct RawEntry {
    // 覆盖后的最终原始值；只用于引用目标扫描，不用于类型解释。
    pub(crate) value: RawValue,
    // 声明该条目的源标识（跨源覆盖后是后来者的标识）。
    pub(crate) source: String,
}

/// 一个 profile 的原始条目视图：合并后的条目、base 与 profile 各自的声明集合。
pub(crate) struct RawTheme {
    // base 与 profile 按挂载顺序合并后的条目（后者覆盖前者）。
    pub(crate) entries: BTreeMap<String, RawEntry>,
    // base 源声明的全部 key。
    pub(crate) base_declared: BTreeSet<String>,
    // profile 源声明的全部 key。
    pub(crate) profile_declared: BTreeSet<String>,
    // base 源标识，用于诊断。
    pub(crate) base_id: String,
    // profile 源标识，用于诊断。
    pub(crate) profile_id: String,
}

impl RawTheme {
    /// 读取并合并 base 与指定 profile 的原始条目。
    ///
    /// 适配器读取失败直接成为 [`ThemeError::Source`]；key 语法、同源重复等校验留给 `TokenStore`。
    pub(crate) fn read(base: &ThemeSource, profile: &ThemeSource) -> Result<Self, ThemeError> {
        let base_batch = read_source(base)?;
        let profile_batch = read_source(profile)?;
        let mut entries = BTreeMap::new();
        let mut base_declared = BTreeSet::new();
        for entry in base_batch {
            base_declared.insert(entry.0.clone());
            entries.insert(
                entry.0,
                RawEntry {
                    value: entry.1,
                    source: base.id().to_owned(),
                },
            );
        }
        let mut profile_declared = BTreeSet::new();
        for (key, value) in profile_batch {
            profile_declared.insert(key.clone());
            // 后挂载的 profile 覆盖 base 里的同名 key。
            entries.insert(
                key,
                RawEntry {
                    value,
                    source: profile.id().to_owned(),
                },
            );
        }
        Ok(Self {
            entries,
            base_declared,
            profile_declared,
            base_id: base.id().to_owned(),
            profile_id: profile.id().to_owned(),
        })
    }

    /// 某一份源声明的 key 集合：`None` 取 base，`Some` 取 profile。
    pub(crate) fn declared(&self, profile: Option<ThemeProfile>) -> &BTreeSet<String> {
        match profile {
            None => &self.base_declared,
            Some(_) => &self.profile_declared,
        }
    }
}

/// 读取一份源的全部条目，把适配器错误包装成 [`ThemeError::Source`]。
fn read_source(source: &ThemeSource) -> Result<Vec<(String, RawValue)>, ThemeError> {
    let batch = source.read().map_err(|error| ThemeError::Source {
        source: source.id().to_owned(),
        message: error.message().to_owned(),
        position: error.position().map(str::to_owned),
    })?;
    Ok(batch
        .entries
        .into_iter()
        .map(|entry| (entry.key, entry.value))
        .collect())
}
