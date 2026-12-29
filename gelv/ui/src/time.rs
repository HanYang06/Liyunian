//! 时间与可控时钟。
//!
//! 动效运行时只通过 [`Clock`] 取时间，不直接读系统时钟；测试用 [`ManualClock`] 推进确定的时间，
//! 不 `sleep` 真实时间（见 [motion.md](../../../docs/design/liyunian-gelv/motion.md) 与
//! [engineering-foundation.md](../../../docs/design/liyunian-gelv/engineering-foundation.md) §3）。
//! 时钟由调用方显式传入，不存在全局可变时钟。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// 单调时钟抽象：返回自某个固定原点起的经过时间。
///
/// 动效运行时与需要时间戳的组件只依赖这个 trait；生产实现用 [`SystemClock`]，
/// 测试与确定性环境用 [`ManualClock`]。
pub trait Clock {
    /// 距离时钟原点的经过时间。单调不减，不受系统墙钟调整影响。
    fn now(&self) -> Duration;
}

/// 生产用真实时钟：以创建时刻为原点，读取操作系统的单调时钟。
#[derive(Debug)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    /// 以当前时刻为原点创建一个真实时钟。
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// 测试用可控时钟：时间只在 [`advance`](Self::advance) / [`set`](Self::set) 时变化。
///
/// 内部用纳秒原子值保存当前时间，可以跨线程共享（`Send + Sync`）；从不读取真实时间。
#[derive(Debug, Default)]
pub struct ManualClock {
    now_ns: AtomicU64,
}

impl ManualClock {
    /// 创建停在 0 的测试时钟。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 把时间向前推进 `by`（饱和到 `u64` 纳秒范围）。
    pub fn advance(&self, by: Duration) {
        let by = u64::try_from(by.as_nanos()).unwrap_or(u64::MAX);
        let _ = self
            .now_ns
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
                Some(current.saturating_add(by))
            });
    }

    /// 把时间直接设为 `to`。
    pub fn set(&self, to: Duration) {
        let to = u64::try_from(to.as_nanos()).unwrap_or(u64::MAX);
        self.now_ns.store(to, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(self.now_ns.load(Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn manual_clock_only_moves_when_advanced() {
        let clock = ManualClock::new();
        assert_eq!(clock.now(), Duration::ZERO);
        clock.advance(Duration::from_millis(16));
        assert_eq!(clock.now(), Duration::from_millis(16));
        clock.advance(Duration::from_millis(16));
        assert_eq!(clock.now(), Duration::from_millis(32));
        clock.set(Duration::from_millis(5));
        assert_eq!(clock.now(), Duration::from_millis(5));
    }

    #[test]
    fn manual_clock_works_as_trait_object_and_is_shareable() {
        let clock = std::sync::Arc::new(ManualClock::new());
        clock.advance(Duration::from_millis(4));
        let handle: std::sync::Arc<dyn Clock + Send + Sync> = clock.clone();
        assert_eq!(handle.now(), Duration::from_millis(4));
    }

    #[test]
    fn system_clock_origin_is_zero_and_monotonic() {
        let clock = SystemClock::new();
        let first = clock.now();
        let second = clock.now();
        assert!(second >= first);
    }
}
