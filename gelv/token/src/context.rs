//! 类型转换的解析上下文：字段路径、引用解析与环检测。
//!
//! 复合值转换器通过 [`ParseContext`] 解析嵌套在字段与列表里的引用，
//! 并把错误位置记录为相对根 token 值的字段路径。上下文由 store 在预热时创建，
//! 转换器只接收只读引用。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::error::TokenValueError;
use crate::key::is_valid_key;
use crate::raw::RawValue;
use crate::value::TokenValue;

/// 合并后的一项原始值及其来源，供引用解析与错误定位使用。
pub(crate) struct RawEntry {
    /// 覆盖后的最终原始值。
    pub(crate) value: RawValue,
    /// 提供这个值的源标识。
    pub(crate) source: String,
    /// 适配器给出的来源信息。
    pub(crate) origin: Option<String>,
}

/// 合并后的原始值表；引用解析在它之上进行。
pub(crate) type RawTable = HashMap<String, RawEntry>;

/// 引用解析的共享状态：key 表与活动解析栈。
pub(crate) struct Resolver<'a> {
    /// 合并后的原始值表。
    table: &'a RawTable,
    /// 正在解析或转换的 key 栈，用于发现嵌套环。
    stack: RefCell<Vec<String>>,
}

impl<'a> Resolver<'a> {
    /// 用合并后的表创建解析器；活动栈初始为空。
    pub(crate) fn new(table: &'a RawTable) -> Self {
        Self {
            table,
            stack: RefCell::new(Vec::new()),
        }
    }

    /// 把根级引用链上的 key 依次压入活动栈。
    pub(crate) fn seed(&self, keys: impl IntoIterator<Item = String>) {
        self.stack.borrow_mut().extend(keys);
    }

    /// 压入一个正在转换的 token key。
    pub(crate) fn push(&self, key: &str) {
        self.stack.borrow_mut().push(key.to_owned());
    }

    /// 弹出最近压入的 token key。
    pub(crate) fn pop(&self) {
        self.stack.borrow_mut().pop();
    }

    /// 查一个 key 的原始值；返回的表引用比解析器借用活得更久。
    fn lookup(&self, key: &str) -> Option<&'a RawValue> {
        let table: &'a RawTable = self.table;
        table.get(key).map(|entry| &entry.value)
    }

    /// 若 key 在活动解析栈上，返回从它开始到栈顶的完整 key 序列；不在栈上时为 `None`。
    ///
    /// 这个后缀是嵌套环消息里“活动前缀”的来源，保证错误列出完整 key 链而不是只列重复的 key。
    fn active_suffix(&self, key: &str) -> Option<Vec<String>> {
        let stack = self.stack.borrow();
        let position = stack.iter().position(|active| active == key)?;
        Some(stack[position..].to_vec())
    }
}

/// 一次引用解析的结果：最终字面值与它所在的 token key。
#[derive(Debug, Clone, Copy)]
pub struct Resolved<'a> {
    /// 最终字面值所在的 token key；没有发生解引用时是根 key。
    pub key: &'a str,
    /// 不再是引用的最终原始值。
    pub value: &'a RawValue,
}

/// 解析一个值时携带的上下文。
///
/// 字段与列表内的引用通过 [`resolve`](Self::resolve)、
/// [`parse`](Self::parse) 与 [`parse_role`](Self::parse_role) 解析；
/// 字段路径通过 [`field`](Self::field) 与 [`item`](Self::item) 累加。
pub struct ParseContext<'a> {
    /// 正在预热的根 token key。
    key: &'a str,
    /// 当前错误路径前缀；根为空串。
    path: String,
    /// 引用解析状态；独立测试上下文没有表。
    resolver: Option<&'a Resolver<'a>>,
}

impl<'a> ParseContext<'a> {
    /// 创建根上下文：根 key 为 `key`、路径为空，引用解析使用 `resolver`。
    pub(crate) fn new(key: &'a str, resolver: &'a Resolver<'a>) -> Self {
        Self {
            key,
            path: String::new(),
            resolver: Some(resolver),
        }
    }

    /// 创建一个不带 token 表的独立上下文，用于直接测试不涉及引用的标量转换器。
    ///
    /// 该上下文遇到引用时返回引用错误，因为没有可解析的表。
    #[must_use]
    pub fn detached(key: &'a str) -> Self {
        Self {
            key,
            path: String::new(),
            resolver: None,
        }
    }

    /// 正在预热的根 token key；错误里的 key 始终是它。
    #[must_use]
    pub fn key(&self) -> &str {
        self.key
    }

    /// 以字段名 `name` 派生路径子上下文。
    #[must_use]
    pub fn field(&self, name: &str) -> Self {
        let path = if self.path.is_empty() {
            name.to_owned()
        } else {
            format!("{}.{name}", self.path)
        };
        Self {
            key: self.key,
            path,
            resolver: self.resolver,
        }
    }

    /// 以列表下标 `index` 派生路径子上下文。
    #[must_use]
    pub fn item(&self, index: usize) -> Self {
        Self {
            key: self.key,
            path: format!("{}[{index}]", self.path),
            resolver: self.resolver,
        }
    }

    /// 沿引用链解析到最终的非引用值。
    ///
    /// 引用按合并后的 key 表解析，因此前向与后向引用等价。活动解析栈里
    /// 已有的 key 再次出现时报告引用环。
    ///
    /// # Errors
    ///
    /// 目标缺失、目标 key 非法、成环，或独立上下文遇到引用时，返回引用错误；
    /// 错误的字段路径是当前上下文路径。
    pub fn resolve<'r>(&'r self, raw: &'r RawValue) -> Result<Resolved<'r>, TokenValueError>
    where
        'a: 'r,
    {
        let RawValue::Ref(target) = raw else {
            return Ok(Resolved {
                key: self.key,
                value: raw,
            });
        };
        let Some(resolver) = self.resolver else {
            return Err(self.reference_error(format!(
                "reference target `{target}` cannot be resolved without a token table"
            )));
        };
        let mut current: &'r str = target.as_str();
        let mut seen: HashSet<&'r str> = HashSet::new();
        let mut chain: Vec<&'r str> = Vec::new();
        loop {
            if !is_valid_key(current) {
                return Err(self.reference_error(format!(
                    "reference target `{current}` is not a valid token key"
                )));
            }
            if let Some(prefix) = resolver.active_suffix(current) {
                // 活动栈上的环：从活动前缀出发，沿本次解析已走过的 key 回到重复的 key。
                let mut cycle = prefix;
                cycle.extend(chain.iter().map(|key| (*key).to_owned()));
                cycle.push(current.to_owned());
                return Err(
                    self.reference_error(format!("reference cycle: {}", cycle.join(" -> ")))
                );
            }
            if !seen.insert(current) {
                chain.push(current);
                return Err(
                    self.reference_error(format!("reference cycle: {}", chain.join(" -> ")))
                );
            }
            chain.push(current);
            let Some(value) = resolver.lookup(current) else {
                return Err(self.reference_error(format!(
                    "reference target `{current}` is missing (reached from `{}`)",
                    self.key
                )));
            };
            match value {
                RawValue::Ref(next) => current = next.as_str(),
                value => {
                    return Ok(Resolved {
                        key: current,
                        value,
                    });
                }
            }
        }
    }

    /// 先解析引用，再把最终值交给 `T` 转换；错误会补上当前字段路径。
    ///
    /// # Errors
    ///
    /// 引用解析失败或 `T` 转换失败时返回错误。若发生了引用解析，
    /// 值转换错误的说明会注明最终 key。
    pub fn parse<T: TokenValue>(&self, raw: &RawValue) -> Result<T, TokenValueError> {
        let was_ref = matches!(raw, RawValue::Ref(_));
        let resolved = self.resolve(raw)?;
        if was_ref && let Some(resolver) = self.resolver {
            resolver.push(resolved.key);
        }
        let result = T::from_raw(resolved.value, self);
        if was_ref && let Some(resolver) = self.resolver {
            resolver.pop();
        }
        let note = was_ref.then_some(resolved.key);
        self.finish(result, note)
    }

    /// 要求 `raw` 本身是引用，再按 `T` 解析；供语义角色字段使用。
    ///
    /// # Errors
    ///
    /// `raw` 不是引用时返回值错误；引用解析或 `T` 转换失败时按
    /// [`parse`](Self::parse) 的规则返回错误。
    pub fn parse_role<T: TokenValue>(&self, raw: &RawValue) -> Result<T, TokenValueError> {
        if !matches!(raw, RawValue::Ref(_)) {
            return Err(self.error(format!(
                "a semantic role field must reference a token, got {}",
                raw.summary()
            )));
        }
        self.parse::<T>(raw)
    }

    /// 解析一个列表字段：先解析字段级引用，再逐项按下标解析列表项。
    ///
    /// 列表字段没有单独的值类型，所以这个辅助方法留在 crate 内，
    /// 供 `Elevation.shadow` 这类列表字段使用。
    pub(crate) fn parse_list<T: TokenValue>(
        &self,
        raw: &RawValue,
    ) -> Result<Vec<T>, TokenValueError> {
        let was_ref = matches!(raw, RawValue::Ref(_));
        let resolved = self.resolve(raw)?;
        if was_ref && let Some(resolver) = self.resolver {
            resolver.push(resolved.key);
        }
        let result = match resolved.value {
            RawValue::List(items) => {
                let mut values = Vec::with_capacity(items.len());
                let mut failure = None;
                for (index, item) in items.iter().enumerate() {
                    match self.item(index).parse::<T>(item) {
                        Ok(value) => values.push(value),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                match failure {
                    Some(error) => Err(error),
                    None => Ok(values),
                }
            }
            other => Err(self.error(format!("expected a list, got {}", other.summary()))),
        };
        if was_ref && let Some(resolver) = self.resolver {
            resolver.pop();
        }
        let note = was_ref.then_some(resolved.key);
        self.finish(result, note)
    }

    /// 在当前位置创建一个值转换错误。
    pub(crate) fn error(&self, message: impl Into<String>) -> TokenValueError {
        TokenValueError::new(message).fill_path(&self.path)
    }

    /// 在当前位置创建一个引用解析错误。
    fn reference_error(&self, message: impl Into<String>) -> TokenValueError {
        TokenValueError::reference(message).fill_path(&self.path)
    }

    /// 为转换结果补上当前路径；发生解引用时给值错误追加最终 key 说明。
    fn finish<T>(
        &self,
        result: Result<T, TokenValueError>,
        resolved_key: Option<&str>,
    ) -> Result<T, TokenValueError> {
        result.map_err(|error| {
            let error = error.fill_path(&self.path);
            match resolved_key {
                Some(key) if !error.is_reference() => {
                    error.append_message(&format!("after resolving references to `{key}`"))
                }
                _ => error,
            }
        })
    }
}
