//! `Icon` 展示组件：闭集 `IconName`（= `gelv_ui::Icon`）与 14 个关联常量 `Icon::Close` 等。
//! `Icon` 不泛型；对任意 `M` 实现 `Into<Element<M>>`（内部展开为 `gelv_ui::icons::IconGlyph`）。

use gelv_ui::icons::IconGlyph;
use gelv_ui::{AccessibleName, Element, IconSize, TextTone};

/// 闭集图标名（与 `assets/icons/registry.json` 的 14 个 v0 名字一一对应；PascalCase 为 Rust 名字）。
pub use gelv_ui::Icon as IconName;

/// 图标展示组件（非泛型；无事件、不可聚焦；默认装饰性，对辅助技术隐藏）。
///
/// 构造：`Icon::new(IconName)`，或页面写法 `Icon::new(Icon::Close)`（`Icon::Close` 是 `IconName`
/// 关联常量）。尺寸只接 `IconSize`（默认 Md），tone 只接 `TextTone`（独立使用时默认 Primary），
/// 颜色由适配层按 `color.text.*` token 解析，不接受裸颜色或像素。调用 [`Icon::accessible_name`]
/// 后成为信息性图标（语义角色 Image + 显式名称）；图标登记名不会自动成为可访问名称。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    name: IconName,
    size: IconSize,
    tone: TextTone,
    accessible_name: Option<AccessibleName>,
}

#[allow(non_upper_case_globals)]
impl Icon {
    /// `check`：勾选、已选中。
    pub const Check: IconName = IconName::Check;
    /// `chevron-down`：向下、展开。
    pub const ChevronDown: IconName = IconName::ChevronDown;
    /// `chevron-left`：向左。
    pub const ChevronLeft: IconName = IconName::ChevronLeft;
    /// `chevron-right`：向右。
    pub const ChevronRight: IconName = IconName::ChevronRight;
    /// `chevron-up`：向上、折叠。
    pub const ChevronUp: IconName = IconName::ChevronUp;
    /// `close`：关闭、清除、取消。
    pub const Close: IconName = IconName::Close;
    /// `error`：错误、失败。
    pub const Error: IconName = IconName::Error;
    /// `info`：信息提示。
    pub const Info: IconName = IconName::Info;
    /// `minus`：部分选中、移除。
    pub const Minus: IconName = IconName::Minus;
    /// `more-horizontal`：更多操作。
    pub const MoreHorizontal: IconName = IconName::MoreHorizontal;
    /// `plus`：添加、增加。
    pub const Plus: IconName = IconName::Plus;
    /// `search`：搜索。
    pub const Search: IconName = IconName::Search;
    /// `success`：成功、已完成。
    pub const Success: IconName = IconName::Success;
    /// `warning`：警告。
    pub const Warning: IconName = IconName::Warning;

    /// 用图标名构造展示组件：默认中档（`IconSize::Md`）、`TextTone::Primary`、装饰性。
    #[must_use]
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: IconSize::Md,
            tone: TextTone::Primary,
            accessible_name: None,
        }
    }

    /// 图标尺寸档（默认 Md；只接 `IconSize`，不接像素）。
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// 语义 tone（缺省继承所在控件；独立使用时默认 Primary；只接 `TextTone`，不接裸颜色）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 信息性图标的显式可访问名称；不调用时为装饰性（对辅助技术隐藏）。
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<AccessibleName>) -> Self {
        self.accessible_name = Some(name.into());
        self
    }
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Icon {
    /// 展开为低层 `IconGlyph` 元素：透传图标、尺寸、tone 与装饰性/名称，不建按钮或事件。
    fn into(self) -> Element<M> {
        let mut glyph = IconGlyph::new(self.name).size(self.size).tone(self.tone);
        glyph = match self.accessible_name {
            Some(name) => glyph.accessible_name(name),
            None => glyph.decorative(true),
        };
        glyph.into()
    }
}
