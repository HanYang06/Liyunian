//! 合并后的原始条目表（crate 内部）：角色、改名残留与语义检查的输入。
//!
//! 这里只做「按挂载顺序把 base、额外共享源与 profile 的条目并起来」这一件事，不做引用解析、环检测或
//! 类型转换；那些语义只属于 `TokenStore`。语义检查在 `TokenStore` 预热成功后才会读取这里保留的原始
//! 条目，用来查看复合字段里的引用目标（哪些角色被引用）。

use std::collections::{BTreeMap, BTreeSet};

use gelv_token::RawValue;

use crate::error::ThemeError;
use crate::source::ThemeSource;

/// 合并后的一条原始条目：值与声明它的源标识。
pub(crate) struct RawEntry {
    // 覆盖后的最终原始值；只用于角色存在性、引用目标与语义检查，不用于类型解释。
    pub(crate) value: RawValue,
    // 声明该条目的源标识（跨源覆盖后是后来者的标识）。
    pub(crate) source: String,
}

/// 一个 profile 的原始条目视图：合并后的条目、各共享源与 profile 各自的声明集合。
pub(crate) struct RawTheme {
    // base、额外共享源与 profile 按挂载顺序合并后的条目（后者覆盖前者）。
    pub(crate) entries: BTreeMap<String, RawEntry>,
    // 共享源依次为 base 与由 `ThemeBundle::with_shared_source` 追加的源：每项是源标识与声明的 key 集合。
    pub(crate) shared_declared: Vec<(String, BTreeSet<String>)>,
    // profile 源声明的全部 key。
    pub(crate) profile_declared: BTreeSet<String>,
    // profile 源标识，用于诊断。
    pub(crate) profile_id: String,
}

impl RawTheme {
    /// 读取并合并 base、额外共享源与指定 profile 的原始条目。
    ///
    /// 挂载顺序是 `base` → `shared` 中按添加顺序 → `profile`，后挂载的同名 key 覆盖先挂载的。
    /// 适配器读取失败直接成为 [`ThemeError::Source`]；key 语法、同源重复等校验留给 `TokenStore`。
    pub(crate) fn read(
        base: &ThemeSource,
        shared: &[ThemeSource],
        profile: &ThemeSource,
    ) -> Result<Self, ThemeError> {
        let mut entries = BTreeMap::new();
        let mut shared_declared = Vec::new();
        for source in std::iter::once(base).chain(shared.iter()) {
            let batch = read_source(source)?;
            let mut declared = BTreeSet::new();
            for (key, value) in batch {
                declared.insert(key.clone());
                entries.insert(
                    key,
                    RawEntry {
                        value,
                        source: source.id().to_owned(),
                    },
                );
            }
            shared_declared.push((source.id().to_owned(), declared));
        }
        let profile_batch = read_source(profile)?;
        let mut profile_declared = BTreeSet::new();
        for (key, value) in profile_batch {
            profile_declared.insert(key.clone());
            // 后挂载的 profile 覆盖 base 与共享源里的同名 key。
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
            shared_declared,
            profile_declared,
            profile_id: profile.id().to_owned(),
        })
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
