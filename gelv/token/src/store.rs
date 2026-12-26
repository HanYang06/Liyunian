//! 驻留的 token store：挂载源、收集需求、预热并冻结。

use std::any::TypeId;
use std::collections::{HashMap, HashSet};

use crate::adapter::SourceToken;
use crate::error::{Stage, TokenError};
use crate::key::is_valid_key;
use crate::raw::RawValue;
use crate::snapshot::{CachedValue, ThemeSnapshot};
use crate::token::{DemandSet, ErasedToken, Token};
use crate::value::TokenValue;

/// 合并后的一项：覆盖后的原始值，以及它来自哪份源，供错误定位。
struct MergedEntry {
    /// 覆盖后的最终原始值。
    value: RawValue,
    /// 提供这个值的源标识。
    source: String,
    /// 适配器给出的来源信息。
    origin: Option<String>,
}

/// 从有序 KV 源和需求集合构建 [`ThemeSnapshot`]。
///
/// 源按顺序挂载；后挂载的源覆盖先前源里的
/// 同名 key。`prepare` 会消耗 store，因此快照不保留源
/// 句柄或文件状态。
#[derive(Default)]
pub struct TokenStore {
    sources: Vec<SourceToken>,
    demands: Vec<ErasedToken>,
}

impl TokenStore {
    /// 创建空的 store。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 把 `source` 挂载在所有已挂载源之后。
    #[must_use]
    pub fn mount(mut self, source: SourceToken) -> Self {
        self.sources.push(source);
        self
    }

    /// 登记一个预热后必须提供的句柄。
    #[must_use]
    pub fn require<T: TokenValue>(mut self, token: Token<T>) -> Self {
        self.demands.push(token.erased());
        self
    }

    /// 加入 `demands` 中收集的所有句柄。
    #[must_use]
    pub fn with_demands(mut self, demands: &DemandSet) -> Self {
        self.demands.extend(demands.entries().iter().cloned());
        self
    }

    /// 读取、合并、解析引用、转换并封存主题。
    ///
    /// # Errors
    ///
    /// 当源不可用或非法、同一源内出现重复 key、引用目标缺失或成环、
    /// 缺少被需求的 key、或值转换失败时，返回 [`TokenError`]。
    /// 失败的主题不会以半成品形式
    /// 返回。
    #[allow(clippy::too_many_lines)]
    pub fn prepare(self) -> Result<ThemeSnapshot, TokenError> {
        // 第一步：按挂载顺序读取并合并所有源。
        let merged = merge_sources(&self.sources)?;
        // 第二步：逐个处理需求——去重、解析引用、转换并缓存。
        let mut seen: HashMap<&'static str, (&'static str, TypeId)> = HashMap::new();
        let mut values: HashMap<(u64, TypeId), CachedValue> = HashMap::new();

        for demand in &self.demands {
            if let Some((existing_name, existing_type)) = seen.get(demand.key) {
                if *existing_type != demand.type_id {
                    return Err(TokenError::new(
                        Stage::Prepare,
                        format!(
                            "token key is demanded with different types: {existing_name} and {}",
                            demand.type_name
                        ),
                    )
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name));
                }
                continue;
            }
            seen.insert(demand.key, (demand.type_name, demand.type_id));

            // 沿 `$ref` 链找到最终的原始值；目标缺失或成环都会在这里报错。
            let (final_key, raw_value, entry) = resolve_reference(&merged, demand)?;

            // 转换失败时补上 key、期望类型、原始值与来源，形成完整诊断。
            let converted = (demand.convert)(raw_value).map_err(|error| {
                let message = if final_key == demand.key {
                    error.message().to_owned()
                } else {
                    format!(
                        "{} (after resolving references to `{final_key}`)",
                        error.message()
                    )
                };
                let mut token_error = TokenError::new(Stage::Prepare, message)
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name)
                    .with_raw(raw_value.summary())
                    .with_source(entry.source.clone());
                if let Some(origin) = &entry.origin {
                    token_error = token_error.with_location(origin.clone());
                }
                token_error
            })?;

            // 64 位哈希碰撞极不可能，但一旦发生必须显式报错。
            if let Some(existing) = values.get(&(demand.id, demand.type_id)) {
                if existing.key != demand.key {
                    return Err(TokenError::new(
                        Stage::Prepare,
                        format!(
                            "token identifier collision between `{}` and `{}`",
                            existing.key, demand.key
                        ),
                    )
                    .with_key(demand.key));
                }
                continue;
            }
            values.insert(
                (demand.id, demand.type_id),
                CachedValue {
                    key: demand.key,
                    value: converted,
                },
            );
        }

        Ok(ThemeSnapshot::new(values))
    }
}

impl std::fmt::Debug for TokenStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TokenStore")
            .field("sources", &self.sources.len())
            .field("demands", &self.demands.len())
            .finish()
    }
}

/// 按挂载顺序读取并合并所有源；同一源内重复 key 立即报错，后挂载的源覆盖先挂载的源。
fn merge_sources(sources: &[SourceToken]) -> Result<HashMap<String, MergedEntry>, TokenError> {
    let mut merged: HashMap<String, MergedEntry> = HashMap::new();
    for source in sources {
        let batch = source.read().map_err(|error| {
            let stage = if error.is_unavailable() {
                Stage::Mount
            } else {
                Stage::Read
            };
            let mut token_error =
                TokenError::new(stage, error.message().to_owned()).with_source(source.id());
            if let Some(position) = error.position() {
                token_error = token_error.with_location(position.to_owned());
            }
            token_error
        })?;
        let mut seen: HashSet<String> = HashSet::new();
        for entry in batch.entries {
            let key = entry.key;
            if !is_valid_key(&key) {
                return Err(TokenError::new(Stage::Read, "invalid token key syntax")
                    .with_source(source.id())
                    .with_key(key));
            }
            if !seen.insert(key.clone()) {
                return Err(
                    TokenError::new(Stage::Read, "duplicate token key in the same source")
                        .with_source(source.id())
                        .with_key(key),
                );
            }
            merged.insert(
                key,
                MergedEntry {
                    value: entry.value,
                    source: source.id().to_owned(),
                    origin: entry.origin,
                },
            );
        }
    }
    Ok(merged)
}

/// 沿 `$ref` 链追踪到最终字面量，同时检测缺失目标、非法目标与引用环。
fn resolve_reference<'a>(
    merged: &'a HashMap<String, MergedEntry>,
    demand: &ErasedToken,
) -> Result<(&'a str, &'a RawValue, &'a MergedEntry), TokenError> {
    let mut current_key: &'a str = demand.key;
    let mut visited: HashSet<&'a str> = HashSet::new();
    let mut path: Vec<&'a str> = Vec::new();
    // 逐跳追踪引用；visited 与 path 用于发现环并给出完整路径。
    loop {
        if !visited.insert(current_key) {
            let mut chain: Vec<&str> = path.clone();
            chain.push(current_key);
            return Err(TokenError::new(
                Stage::Prepare,
                format!("reference cycle: {}", chain.join(" -> ")),
            )
            .with_key(demand.key)
            .with_expected_type(demand.type_name));
        }
        path.push(current_key);
        let Some(entry) = merged.get(current_key) else {
            return if current_key == demand.key {
                Err(TokenError::new(Stage::Prepare, "required token is missing")
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name))
            } else {
                Err(TokenError::new(
                    Stage::Merge,
                    format!(
                        "reference target `{current_key}` is missing (reached from `{}`)",
                        demand.key
                    ),
                )
                .with_key(current_key)
                .with_expected_type(demand.type_name))
            };
        };
        match &entry.value {
            RawValue::Ref(target) => {
                if !is_valid_key(target) {
                    return Err(TokenError::new(
                        Stage::Merge,
                        format!("reference target `{target}` is not a valid token key"),
                    )
                    .with_key(current_key)
                    .with_expected_type(demand.type_name));
                }
                current_key = target.as_str();
            }
            value => return Ok((current_key, value, entry)),
        }
    }
}
