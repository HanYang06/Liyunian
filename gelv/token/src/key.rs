//! Token key 语法。

/// 判断 `key` 是否为合法的 token key。
///
/// key 由一个或多个用 `.` 分隔的非空段组成；每段只能包含
/// 小写 ASCII 字母和数字。例如 `color.bg.canvas`、
/// `space.3`、`motion.duration.fast`。
#[must_use]
pub fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.split('.').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

/// key 的稳定 64 位哈希，用作快照查找标识。
///
/// FNV-1a 可在 const 上下文中确定计算，与进程状态无关。
#[allow(clippy::cast_lossless)]
pub(crate) const fn hash_key(key: &str) -> u64 {
    // FNV-1a 64 位的初始偏移与质数。
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let bytes = key.as_bytes();
    let mut hash = OFFSET;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(PRIME);
        index += 1;
    }
    hash
}
