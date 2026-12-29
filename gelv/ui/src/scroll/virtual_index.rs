//! 虚拟列表的内部支撑：Fenwick 高度前缀和、待修正滚动请求与惰性 key 源登记。

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::types::ScrollAlign;

/// 按当前高度（已测或估计）的前缀和树（Fenwick）：总高度 O(1)、点更新与前缀定位 O(log n)，
/// 让虚拟列表的每帧工作量只与“可见 + overscan”成正比，不做 O(n) 全量高度求和。
#[derive(Clone, Debug, Default)]
pub(super) struct HeightIndex {
    // 1 起下标的树；tree[0] 不用。
    pub(super) tree: Vec<f64>,
    // 元素个数。
    pub(super) len: usize,
    // 所有元素高度之和。
    pub(super) total: f64,
}

impl HeightIndex {
    /// 用一组高度线性建树。
    pub(super) fn build(heights: &[f64]) -> Self {
        let len = heights.len();
        let mut tree = Vec::with_capacity(len + 1);
        tree.push(0.0);
        tree.extend_from_slice(heights);
        for i in 1..=len {
            let j = i + i.isolate_lowest_one();
            if j <= len {
                let value = tree[i];
                tree[j] += value;
            }
        }
        let total: f64 = heights.iter().sum();
        Self { tree, len, total }
    }

    /// 第 `index` 项高度变化 `delta`（已测回填或失效时调用）。
    pub(super) fn add(&mut self, index: usize, delta: f64) {
        if index >= self.len {
            return;
        }
        let mut i = index + 1;
        while i <= self.len {
            self.tree[i] += delta;
            i += i.isolate_lowest_one();
        }
        self.total += delta;
    }

    /// 前 `end` 项的高度之和（`prefix(0) = 0`）。
    pub(super) fn prefix(&self, end: usize) -> f64 {
        let mut i = end.min(self.len);
        let mut sum = 0.0;
        while i > 0 {
            sum += self.tree[i];
            i -= i.isolate_lowest_one();
        }
        sum
    }

    /// 总高度。
    pub(super) fn total(&self) -> f64 {
        self.total
    }

    /// 满足 `prefix(k) <= value` 的最大 k（0..=len）：即结束位置不超过 `value` 的项数。
    pub(super) fn count_le(&self, value: f64) -> usize {
        self.count_bound(value, true)
    }

    /// 起始位置小于 `value` 的项数（`prefix(i) < value` 的 i ∈ 0..len 的数量）：可视区间用
    /// `count_start_lt(bottom)` 作为“最后可见索引 + 1”；`value <= 0` 时为 0。
    pub(super) fn count_start_lt(&self, value: f64) -> usize {
        if self.len == 0 || value <= 0.0 {
            return 0;
        }
        (self.count_bound(value, false) + 1).min(self.len)
    }

    /// 二分提升求最大 k：`inclusive` 时条件为 `prefix(k) <= value`，否则 `< value`。
    pub(super) fn count_bound(&self, value: f64, inclusive: bool) -> usize {
        if self.len == 0 {
            return 0;
        }
        let mut index = 0usize;
        let mut sum = 0.0;
        let mut step = 1usize << (usize::BITS - 1 - self.len.leading_zeros());
        while step > 0 {
            let next = index + step;
            if next <= self.len {
                let candidate = sum + self.tree[next];
                let ok = if inclusive {
                    candidate <= value
                } else {
                    candidate < value
                };
                if ok {
                    index = next;
                    sum = candidate;
                }
            }
            step >>= 1;
        }
        index
    }
}

/// 待修正的按 key/index 滚动请求：目标项尚未实测，等它的实测高度回填后按真实高度修正一次。
#[derive(Clone, Debug)]
pub(super) struct PendingRequest<K> {
    // 目标项的稳定 key（数据更新后按 key 继续指向同一项）。
    pub(super) key: K,
    // 目标项的逻辑索引（惰性模式不查 key → 索引，修正时直接按索引复用；eager 模式由 key 决定）。
    pub(super) index: usize,
    // 对齐方式。
    pub(super) align: ScrollAlign,
    // 请求发起时的纵向偏移（Nearest 修正时作为“是否已可见”的基准，避免反复抖动）。
    pub(super) origin_y: f64,
}

/// 惰性 key 源（运行时接线用）：逻辑项 `count` 与 `key_at` 闭包；只有实现项/锚点/语义解析需要时
/// 才调用 `key_at`，不预先物化全部 key。`active_index`/`selected_index` 让运行时按索引移动活动项、
/// 记录集合语义，不因没有 key 列表而退化为全量扫描。
pub(super) struct LazyVirtual<K> {
    // 逻辑项总数。
    pub(super) count: usize,
    // 第 index 项稳定 key 的按需来源句柄（闭包按线程登记在 `LAZY_KEY_SOURCES`；这里只存数字句柄，
    // 让 `VirtualListState<K>` 不因 `Rc<dyn Fn>` 变成 `!Send`——`ViewSession` 等要求状态 `Send`）。
    pub(super) key_source: usize,
    // 活动项的逻辑索引（roving 焦点落点；固定实现项）。
    pub(super) active_index: Option<usize>,
    // 选中项的逻辑索引（父层 selected_key 解析一次后缓存）。
    pub(super) selected_index: Option<usize>,
    // 逻辑 key 类型占位（K 已由 `VirtualInner<K>` 的其它字段约束；这里只保持类型参数）。
    pub(super) _marker: std::marker::PhantomData<K>,
}

impl<K> Drop for LazyVirtual<K> {
    fn drop(&mut self) {
        unregister_lazy_keys(self.key_source);
    }
}

impl<K: Clone + 'static> LazyVirtual<K> {
    // 第 index 项的稳定 key：按需调用登记线程上的 key 闭包一次。
    pub(super) fn key_at(&self, index: usize) -> K {
        lazy_key(self.key_source, index)
    }
}

// 线程局部惰性 key 源登记表：`VirtualListState` 在互斥锁内只保存数字句柄（不保存闭包本身），因此保持
// `Send`；闭包本体登记在配置它的线程上（页面视图/运行时都在 UI 线程访问同一个列表）。句柄按单调递增分配，
// `LazyVirtual::drop` 注销（若在别的线程 drop，登记线程的表项会保留到进程结束，属跨线程 drop 的已知小泄漏）。
thread_local! {
    static LAZY_KEY_SOURCES: RefCell<HashMap<usize, Rc<dyn Any>>> = RefCell::new(HashMap::new());
    static NEXT_LAZY_KEY_SOURCE: Cell<usize> = const { Cell::new(1) };
}

// 登记一份惰性 key 闭包并返回句柄。
pub(super) fn register_lazy_keys<K: Clone + 'static>(key_at: Rc<dyn Fn(usize) -> K>) -> usize {
    let handle = NEXT_LAZY_KEY_SOURCE.with(|next| {
        let handle = next.get();
        next.set(handle + 1);
        handle
    });
    let erased: Rc<dyn Any> = Rc::new(key_at);
    LAZY_KEY_SOURCES.with(|sources| {
        sources.borrow_mut().insert(handle, erased);
    });
    handle
}

// 注销句柄（已注销/其它线程登记时无操作）。
pub(super) fn unregister_lazy_keys(handle: usize) {
    let _ = LAZY_KEY_SOURCES.try_with(|sources| {
        sources.borrow_mut().remove(&handle);
    });
}

// 按句柄在登记线程上取一次稳定 key；句柄缺失或类型不匹配是运行时接线错误（可读 panic）。
pub(super) fn lazy_key<K: Clone + 'static>(handle: usize, index: usize) -> K {
    let source: Rc<dyn Fn(usize) -> K> = LAZY_KEY_SOURCES.with(|sources| {
        let borrow = sources.borrow();
        let Some(any) = borrow.get(&handle) else {
            panic!("惰性虚拟列表 key 源缺失：VirtualListState 只能在配置它的线程上使用");
        };
        any.downcast_ref::<Rc<dyn Fn(usize) -> K>>()
            .unwrap_or_else(|| panic!("惰性虚拟列表 key 源类型不匹配"))
            .clone()
    });
    source(index)
}
