//! 不可变、已预热的主题快照。

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::error::{Stage, TokenError};
use crate::token::Token;
use crate::value::TokenValue;

/// 已预热的值缓存项：保留 key 用于哈希冲突诊断，值以类型擦除形式存放。
pub(crate) struct CachedValue {
    /// 该值对应的原始 token key。
    pub(crate) key: &'static str,
    /// 已转换并装箱的值；只有用匹配的 `TypeId` 才能取回。
    pub(crate) value: Box<dyn Any + Send + Sync>,
}

/// 快照内部的只读值表，键是 `(key 哈希, 值类型)`。
struct SnapshotInner {
    values: HashMap<(u64, TypeId), CachedValue>,
}

/// 不可变、已完整预热的主题。
///
/// 快照由 [`TokenStore::prepare`](crate::TokenStore::prepare) 产出，
/// 只持有已转换、已校验的值。读取快照不会触碰源
/// 文件、不做字符串查 key，也不会临时转换值。
#[derive(Clone)]
pub struct ThemeSnapshot {
    inner: Arc<SnapshotInner>,
}

impl ThemeSnapshot {
    /// 用已准备好的值表创建快照。
    pub(crate) fn new(values: HashMap<(u64, TypeId), CachedValue>) -> Self {
        Self {
            inner: Arc::new(SnapshotInner { values }),
        }
    }

    /// 返回本快照已预热句柄的类型化值。
    ///
    /// # Panics
    ///
    /// 当 `token` 不在本快照已预热的需求集合中，或缓存值与句柄的期望类型不符时
    /// 触发 panic。这两种情况都属于编程错误；
    /// [`try_get`](Self::try_get) 则以错误形式返回。
    #[must_use]
    pub fn get<T: TokenValue>(&self, token: Token<T>) -> T {
        self.try_get(token)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// 返回已预热句柄的类型化值，或一条诊断错误。
    ///
    /// # Errors
    ///
    /// 当句柄未在本快照中预热，或缓存值的类型不符时，
    /// 返回阶段为 [`Stage::Use`] 的 [`TokenError`]。
    pub fn try_get<T: TokenValue>(&self, token: Token<T>) -> Result<T, TokenError> {
        // 用 (key 哈希, 值类型) 直接查表，不做字符串比较。
        let lookup = (token.id(), TypeId::of::<T>());
        let Some(cached) = self.inner.values.get(&lookup) else {
            return Err(TokenError::new(
                Stage::Use,
                "token was not prepared in this theme snapshot",
            )
            .with_key(token.key())
            .with_expected_type(T::TYPE_NAME));
        };
        cached.value.downcast_ref::<T>().cloned().ok_or_else(|| {
            TokenError::new(Stage::Use, "prepared value has an unexpected type")
                .with_key(token.key())
                .with_expected_type(T::TYPE_NAME)
        })
    }
}

impl fmt::Debug for ThemeSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ThemeSnapshot")
            .field("prepared", &self.inner.values.len())
            .finish()
    }
}
