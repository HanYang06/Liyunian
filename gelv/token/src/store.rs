//! 驻留的 token store：挂载源、收集需求、预热并冻结。

use std::any::TypeId;
use std::collections::{HashMap, HashSet};

use crate::adapter::SourceToken;
use crate::context::{ParseContext, RawEntry, RawTable, Resolver};
use crate::error::{Stage, TokenError};
use crate::key::is_valid_key;
use crate::raw::RawValue;
use crate::snapshot::{CachedValue, ThemeSnapshot};
use crate::token::{DemandSet, ErasedToken, Token};
use crate::value::TokenValue;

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
    /// 失败的主题不会以半成品形式返回。
    #[allow(clippy::too_many_lines)]
    pub fn prepare(self) -> Result<ThemeSnapshot, TokenError> {
        // 第一步：按挂载顺序读取并合并所有源。
        let merged = merge_sources(&self.sources)?;
        // 第二步：逐个处理需求——去重、解析顶层引用、转换并缓存。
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

            // 沿顶层 `$ref` 链找到最终字面值，并记录整条 key 链供字段引用判环。
            let top = resolve_top_level(&merged, demand)?;
            let resolver = Resolver::new(&merged);
            resolver.seed(top.chain.iter().cloned());
            let ctx = ParseContext::new(demand.key, &resolver);

            // 转换失败时补上 key、期望类型、字段路径、原始值与来源，形成完整诊断。
            let converted = (demand.convert)(top.value, &ctx).map_err(|error| {
                let stage = if error.is_reference() {
                    Stage::Merge
                } else {
                    Stage::Prepare
                };
                let message = if !error.is_reference() && top.final_key != demand.key {
                    format!(
                        "{} (after resolving references to `{}`)",
                        error.message(),
                        top.final_key
                    )
                } else {
                    error.message().to_owned()
                };
                let mut token_error = TokenError::new(stage, message)
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name)
                    .with_raw(top.value.summary())
                    .with_source(top.entry.source.clone());
                if let Some(path) = error.path() {
                    token_error = token_error.with_field_path(path);
                }
                if let Some(origin) = &top.entry.origin {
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

/// 顶层引用链解析后的结果。
struct TopLevel<'a> {
    /// 从需求 key 到最终 key 的访问顺序（含两端），用于初始化活动解析栈。
    chain: Vec<String>,
    /// 最终字面值所在 key。
    final_key: String,
    /// 最终字面值。
    value: &'a RawValue,
    /// 提供最终值的条目。
    entry: &'a RawEntry,
}

/// 沿需求 key 的顶层引用链找到最终字面值；缺失、非法目标与环分别报到正确阶段。
#[allow(clippy::too_many_lines)]
fn resolve_top_level<'a>(
    merged: &'a RawTable,
    demand: &ErasedToken,
) -> Result<TopLevel<'a>, TokenError> {
    let mut current = demand.key.to_owned();
    let mut seen: HashSet<String> = HashSet::new();
    let mut chain: Vec<String> = Vec::new();
    let mut last: Option<&'a RawEntry> = None;
    loop {
        if !seen.insert(current.clone()) {
            chain.push(current);
            let error = TokenError::new(
                Stage::Merge,
                format!("reference cycle: {}", chain.join(" -> ")),
            )
            .with_key(demand.key)
            .with_expected_type(demand.type_name);
            return Err(with_last_entry(error, last));
        }
        chain.push(current.clone());
        let Some(entry) = merged.get(&current) else {
            if current == demand.key {
                return Err(TokenError::new(Stage::Prepare, "required token is missing")
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name));
            }
            let error = TokenError::new(
                Stage::Merge,
                format!(
                    "reference target `{current}` is missing (reached from `{}`)",
                    demand.key
                ),
            )
            .with_key(demand.key)
            .with_expected_type(demand.type_name);
            return Err(with_last_entry(error, last));
        };
        last = Some(entry);
        match &entry.value {
            RawValue::Ref(target) => {
                if !is_valid_key(target) {
                    let error = TokenError::new(
                        Stage::Merge,
                        format!("reference target `{target}` is not a valid token key"),
                    )
                    .with_key(demand.key)
                    .with_expected_type(demand.type_name)
                    .with_raw(entry.value.summary())
                    .with_source(entry.source.clone());
                    let error = match &entry.origin {
                        Some(origin) => error.with_location(origin.clone()),
                        None => error,
                    };
                    return Err(error);
                }
                current.clone_from(target);
            }
            value => {
                return Ok(TopLevel {
                    chain,
                    final_key: current,
                    value,
                    entry,
                });
            }
        }
    }
}

/// 给引用错误补上最后一条存在条目的原始值摘要、源与位置。
fn with_last_entry(mut error: TokenError, entry: Option<&RawEntry>) -> TokenError {
    if let Some(entry) = entry {
        error = error
            .with_raw(entry.value.summary())
            .with_source(entry.source.clone());
        if let Some(origin) = &entry.origin {
            error = error.with_location(origin.clone());
        }
    }
    error
}

/// 按挂载顺序读取并合并所有源；同一源内重复 key 立即报错，后挂载的源覆盖先挂载的源。
fn merge_sources(sources: &[SourceToken]) -> Result<RawTable, TokenError> {
    let mut merged: RawTable = HashMap::new();
    for source in sources {
        let batch = source.read().map_err(|error| {
            let stage = if error.is_unavailable() {
                Stage::Mount
            } else {
                Stage::Read
            };
            let mut token_error =
                TokenError::new(stage, error.message().to_owned()).with_source(source.id());
            if let Some(key) = error.key() {
                token_error = token_error.with_key(key.to_owned());
            }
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
                RawEntry {
                    value: entry.value,
                    source: source.id().to_owned(),
                    origin: entry.origin,
                },
            );
        }
    }
    Ok(merged)
}
