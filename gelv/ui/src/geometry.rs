//! 平台无关的几何值：点、尺寸与矩形，单位一律是逻辑单位 dp。
//!
//! 布局与命中测试都以这里的矩形为准；dp 到设备像素的取整只在渲染适配器边界发生
//! （见 [box-model.md](../../../docs/design/liyunian-gelv/box-model.md) §3、
//! [theme-metrics.md](../../../docs/design/liyunian-gelv/theme-metrics.md) §4）。

/// 逻辑坐标中的点（dp）。原点在左上角，x 向右、y 向下。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// x 坐标（dp）。
    pub x: f64,
    /// y 坐标（dp）。
    pub y: f64,
}

impl Point {
    /// 用 x、y 构造一个点。
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// 逻辑尺寸（dp）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// 宽度（dp）。
    pub width: f64,
    /// 高度（dp）。
    pub height: f64,
}

impl Size {
    /// 用宽、高构造一个尺寸。
    #[must_use]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// 逻辑坐标中的矩形（dp）：左上角原点加宽高。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// 左上角原点。
    pub origin: Point,
    /// 宽高。
    pub size: Size,
}

impl Rect {
    /// 用 x、y、宽、高构造一个矩形。
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            origin: Point::new(x, y),
            size: Size::new(width, height),
        }
    }

    /// 右边缘的 x 坐标。
    #[must_use]
    pub const fn right(&self) -> f64 {
        self.origin.x + self.size.width
    }

    /// 下边缘的 y 坐标。
    #[must_use]
    pub const fn bottom(&self) -> f64 {
        self.origin.y + self.size.height
    }

    /// 四边同时内缩 `inset`（dp）；宽高不会变成负数。
    #[must_use]
    pub fn inset(&self, inset: f64) -> Self {
        let width = (self.size.width - inset * 2.0).max(0.0);
        let height = (self.size.height - inset * 2.0).max(0.0);
        Self {
            origin: Point::new(self.origin.x + inset, self.origin.y + inset),
            size: Size::new(width, height),
        }
    }

    /// 两个矩形的交集；没有重叠（或面积为零）时返回 `None`。
    #[must_use]
    pub fn intersect(&self, other: &Self) -> Option<Self> {
        let left = self.origin.x.max(other.origin.x);
        let top = self.origin.y.max(other.origin.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= left || bottom <= top {
            None
        } else {
            Some(Self::new(left, top, right - left, bottom - top))
        }
    }

    /// 点是否落在矩形内（含左/上边，不含右/下边，半开区间）。
    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.origin.x
            && point.x < self.right()
            && point.y >= self.origin.y
            && point.y < self.bottom()
    }
}
