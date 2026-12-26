//! 类型化 token 句柄与需求集合。

use std::any::{Any, TypeId};
use std::fmt;
use std::marker::PhantomData;

use crate::context::ParseContext;
use crate::error::TokenValueError;
use crate::key::hash_key;
use crate::raw::RawValue;
use crate::value::TokenValue;

/// 指向某个 token key 的类型化句柄。
///
/// 句柄保存规范 key、预先算好的 64 位标识和
/// 期望的值类型；它不持有值，也不持有源路径。值要通过
/// `get` 从 [`ThemeSnapshot`](crate::ThemeSnapshot) 显式取出。
pub struct Token<T> {
    // 规范 key。
    key: &'static str,
    // key 的 64 位哈希，`get` 时用整数查表。
    id: u64,
    // 只用来标记期望值类型，不参与数据布局。
    marker: PhantomData<fn() -> T>,
}

impl<T> Token<T> {
    /// 为 `key` 创建句柄。
    ///
    /// key 在预热主题时校验；非法或缺失的 key 会成为
    /// 预热错误，绝不静默回退。
    #[must_use]
    pub const fn new(key: &'static str) -> Self {
        Self {
            key,
            id: hash_key(key),
            marker: PhantomData,
        }
    }

    /// 该句柄指向的规范 token key。
    #[must_use]
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// 快照查找用的 key 哈希。
    pub(crate) const fn id(&self) -> u64 {
        self.id
    }
}

impl<T: TokenValue> Token<T> {
    /// 生成类型擦除的需求项，供 store 预热使用。
    pub(crate) fn erased(&self) -> ErasedToken {
        ErasedToken {
            key: self.key,
            id: self.id,
            type_id: TypeId::of::<T>(),
            type_name: T::TYPE_NAME,
            convert: convert_value::<T>,
        }
    }
}

impl<T> Clone for Token<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Token<T> {}

impl<T> fmt::Debug for Token<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Token")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl<T> PartialEq for Token<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T> Eq for Token<T> {}

/// 擦除后的转换函数：原始值与解析上下文产出装箱的类型化值。
type ConvertFn =
    fn(&RawValue, &ParseContext<'_>) -> Result<Box<dyn Any + Send + Sync>, TokenValueError>;

/// 把类型化值的转换函数擦除为 `Box<dyn Any>`，供快照缓存。
fn convert_value<T: TokenValue>(
    raw: &RawValue,
    ctx: &ParseContext<'_>,
) -> Result<Box<dyn Any + Send + Sync>, TokenValueError> {
    T::from_raw(raw, ctx).map(|value| Box::new(value) as Box<dyn Any + Send + Sync>)
}

/// 类型擦除后的需求项：key、标识、期望类型和转换函数。
#[derive(Clone)]
pub(crate) struct ErasedToken {
    pub(crate) key: &'static str,
    pub(crate) id: u64,
    pub(crate) type_id: TypeId,
    pub(crate) type_name: &'static str,
    pub(crate) convert: ConvertFn,
}

impl fmt::Debug for ErasedToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ErasedToken")
            .field("key", &self.key)
            .field("type_name", &self.type_name)
            .finish_non_exhaustive()
    }
}

/// 主题启用前必须预热的一组句柄。
///
/// 需求集合可以显式登记，也可以在构建视图时逐步累积，
/// 最后一次性交给 store 预热。
#[derive(Debug, Clone, Default)]
pub struct DemandSet {
    tokens: Vec<ErasedToken>,
}

impl DemandSet {
    /// 创建空的需求集合。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 向需求集合加入一个类型化句柄。
    pub fn require<T: TokenValue>(&mut self, token: Token<T>) {
        self.tokens.push(token.erased());
    }

    /// 加入一个类型化句柄并返回自身，便于链式调用。
    #[must_use]
    pub fn with<T: TokenValue>(mut self, token: Token<T>) -> Self {
        self.require(token);
        self
    }

    /// 把 `other` 中的所有需求加入本集合。
    pub fn extend(&mut self, other: &Self) {
        self.tokens.extend(other.tokens.iter().cloned());
    }

    /// 已登记的句柄数量，包含重复项。
    #[must_use]
    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    /// 集合中是否没有任何句柄。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// 供 store 读取的类型擦除需求项。
    pub(crate) fn entries(&self) -> &[ErasedToken] {
        &self.tokens
    }
}
