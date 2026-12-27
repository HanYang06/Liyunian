//! `Progress`：确定/不定进度条（轨道 + 进度段；语义 role Progress）。
//!
//! `new(name)` 的可访问名称必填（`AccessibleName`；空/仅空白 panic）；`label` 可选可见标签同时作为可访问
//! 名称（覆盖 `name`）；`value(f64)` 为 `0.0..=1.0` 的归一化进度（NaN 归 0、越界夹取）；`indeterminate(true)`
//! 进入不定模式（运行时叠加 `Activity::Indeterminate`：以轨道底色重绘并在其上按 `ProgressLoop`
//! `slow`+`linear` 线性滑动 1/3 宽强调段；减少动态效果下停在左端静态起点，与组件的静态分段一致）。
//! 确定模式随数据更新直接显示填充段（不做值插值，motion.md §3「进度」）。高度随 `ControlSize`：
//! Sm/Md/Lg = `space.1/space.2/space.3`（2/4/8dp）；轨道 `bg.subtle`，进度段用 `StatusTone` 语义色。
//! 进度值/范围语义：`FocusScope::range(RangeValue)` 把归一化值写入语义 `range`（min=0、max=1、now=value；
//! `indeterminate(true)` 时 `value=None` 表达不确定态；不伪造百分比）。
//! 不定模式与确定模式的填充段都使用 `FillWeight` 权重分配（轨道内水平 Fill 子项按权重比例分配剩余空间），
//! 不涉及像素/百分比裸样式值。

use gelv_token::{Length, Token};

use gelv_ui::box_model::FillWeight;
use gelv_ui::semantics::{RangeValue, Role};
use gelv_ui::{
    AccessibleName, Activity, Box, Element, FocusScope, Frame, SizeRule, Text, TextTone, tokens,
};

use crate::ControlSize;
use crate::spinner::{StatusTone, tone_color};

/// Progress 组件：可访问名称 + 归一化值/不定模式 + 可选可见标签 + 尺寸档 + 语气。
#[derive(Clone)]
pub struct Progress {
    name: AccessibleName,
    value: f64,
    indeterminate: bool,
    label: Option<String>,
    size: ControlSize,
    tone: StatusTone,
}

impl Progress {
    /// 用可访问名称创建 Progress（默认确定模式，值 0、Md、Accent；`AccessibleName` 对空/仅空白名称 panic）。
    #[must_use]
    pub fn new(name: impl Into<AccessibleName>) -> Self {
        Self {
            name: name.into(),
            value: 0.0,
            indeterminate: false,
            label: None,
            size: ControlSize::Md,
            tone: StatusTone::Accent,
        }
    }

    /// 设置归一化进度（`0.0..=1.0`；NaN 归 0，越界夹取）。进度值域是数据语义，不是样式量。
    #[must_use]
    pub fn value(mut self, value: f64) -> Self {
        self.value = if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        };
        self
    }

    /// 设置不定模式（忽略 `value`；静态显示约 1/3 的强调段，运行时按 `ProgressLoop` 相位滑动强调段）。
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// 设置可见标签（次要文本色，位于进度条上方；同时作为可访问名称，覆盖 `new` 的名称）。
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// 设置尺寸档（轨道厚度 Sm 2 / Md 4 / Lg 8dp；默认 Md）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 设置语义语气色（默认 Accent）。
    #[must_use]
    pub fn tone(mut self, tone: StatusTone) -> Self {
        self.tone = tone;
        self
    }

    /// 轨道厚度（`space.1/space.2/space.3` 随尺寸档）。
    fn track_height(&self) -> Token<Length> {
        match self.size {
            ControlSize::Sm => tokens::SPACE_1,
            ControlSize::Md => tokens::SPACE_2,
            ControlSize::Lg => tokens::SPACE_3,
        }
    }
}

// 组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into, clippy::too_many_lines)]
impl<M: Clone + 'static> Into<Element<M>> for Progress {
    /// 展开为 `FocusScope`（role Progress，名称=标签或名称，不陷阱）包裹的 [可选标签 + 轨道]。
    fn into(self) -> Element<M> {
        let accessible_name = self
            .label
            .clone()
            .unwrap_or_else(|| self.name.as_str().to_owned());
        let height = self.track_height();
        let tone = self.tone;
        // 段权重表：权重为 0 表示空段不绘制（只保留填充段）。权重相对归一化，不表达像素。
        let segments: Vec<(u32, bool)> = if self.indeterminate {
            vec![(1, true), (2, false)]
        } else {
            let percent = (self.value.clamp(0.0, 1.0) * 100.0).round();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let filled = percent as u32;
            if filled == 0 {
                Vec::new()
            } else if filled >= 100 {
                vec![(1, true)]
            } else {
                vec![(filled, true), (100 - filled, false)]
            }
        };

        let mut track = Frame::<M>::row()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(height))
            .radius(tokens::RADIUS_FULL)
            .background(tokens::BG_SUBTLE);
        if self.indeterminate {
            // 不定模式：运行时覆盖绘制轨道底色与滑动强调段（静态分段是减少动态效果/降级路径的可见兜底）。
            track = track.activity(Activity::Indeterminate {
                fill: tone_color(tone),
            });
        }
        for (weight, filled) in segments {
            let mut segment = Box::new()
                .width(SizeRule::fill(FillWeight::new(weight)))
                .height(SizeRule::fill(FillWeight::ONE))
                .radius(tokens::RADIUS_FULL);
            if filled {
                segment = segment.background(tone_color(tone));
            }
            track = track.child(segment);
        }

        let mut content = Frame::<M>::column()
            .gap(tokens::SPACE_1)
            .width(SizeRule::fill(FillWeight::ONE));
        if let Some(label) = self.label {
            content = content.child(Text::label(label).tone(TextTone::Secondary));
        }
        content = content.child(track);

        // 归一化进度值域 0..=1；不确定态用 `RangeValue::indeterminate`（value=None），不伪造百分比。
        let range = if self.indeterminate {
            RangeValue::indeterminate(0.0, 1.0)
        } else {
            RangeValue::new(self.value, 0.0, 1.0)
        };
        FocusScope::new(content)
            .role(Role::Progress)
            .name(accessible_name)
            .range(range)
            .trap(false)
            .into()
    }
}
