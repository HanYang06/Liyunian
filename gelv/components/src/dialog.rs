//! `Dialog<M>` / `DialogSize`：模态确认/短任务对话框（映射 `gelv_ui::Modal` 原语）。
//!
//! 可见标题兼可访问名称（空/仅空白标题静态诊断「Dialog 标题不能为空（可访问名称来源）」）；可选描述、
//! 内容区、actions 区、可选关闭按钮（名称「关闭」，发 CloseButton 关闭请求）；`DialogSize` 为语义宽度档
//! （Sm/Md/Lg = 3/4/5 × `space.10` = 288/384/480dp，受浮层安全区/视口约束；当前 106 个 token 无专用
//! dialog.width 角色，故用间距 token 整数倍，见过程记录）。内容根为纵向 `Frame` + 零高宽度标尺；actions
//! 行 Hug 排列（不加 Fill，避免 Hug 容器把 Fill 当成安全区全宽）。遮罩、焦点陷阱、初始焦点、归还、Esc/
//! 外部点击/关闭协议由 `Modal` 原语与运行时浮层接线处理；关闭按钮与 actions 内的 Pressable 需运行时
//! 浮层内容 hook（m4-overlays-content）才能挂载/激活，当前真实窗口仅能在无交互内容时验证打开/Esc/外部点击。

use std::rc::Rc;

use gelv_ui::icons::IconGlyph;
use gelv_ui::overlays::DismissReason;
use gelv_ui::semantics::Role;
use gelv_ui::{
    CrossAxis, Element, Frame, HStack, Icon, IconSize, MainAxis, Modal as UiModal, Pressable,
    SizeRule, Text, TextTone, tokens,
};

use crate::palette::CONTROL_RADIUS;

/// Dialog 空标题的静态诊断（契约错误表原文）。
pub(crate) const DIALOG_MISSING_TITLE: &str = "Dialog 标题不能为空（可访问名称来源）";

/// 对话框宽度档（闭枚举；默认 Md；宽度随档位增大且受视口安全区约束）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogSize {
    /// 小档（3 × space.10 = 288dp，窄确认框）。
    Sm,
    /// 中档（默认；4 × space.10 = 384dp）。
    #[default]
    Md,
    /// 大档（5 × space.10 = 480dp，内容较多的短任务）。
    Lg,
}

/// 每档宽度由 `space.10`（96dp）整数倍给出：3/4/5。
pub(crate) const fn dialog_width_cells(size: DialogSize) -> usize {
    match size {
        DialogSize::Sm => 3,
        DialogSize::Md => 4,
        DialogSize::Lg => 5,
    }
}

/// 零高宽度标尺：HStack 的子项固定 `space.10` × cells，撑开 Hug 内容框的宽度（不可见、无语义、无高度）。
fn width_ruler<M: Clone + 'static>(size: DialogSize) -> Element<M> {
    let cells = dialog_width_cells(size);
    let mut ruler = HStack::<M>::new().height(SizeRule::fixed(tokens::SPACE_0));
    for _ in 0..cells {
        ruler = ruler.child(
            gelv_ui::Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_0)),
        );
    }
    ruler.into()
}

/// 模态对话框（`M: Clone + 'static`）。
///
/// 构造：`new(title)`；`open` 父层持有（默认 false）；`description` 可选可访问描述（同时可见）；
/// `body`/`actions` 可选槽位（actions 通常为 Button，按钮自行 on_press，Dialog 不拦截/不重复发消息）；
/// `size` 默认 Md；`show_close_button` 默认 false（显示时名称为「关闭」，点击按 `on_dismiss(CloseButton)`
/// 或 `on_open_change(false)` 关闭协议发一条消息）；`dismiss_on_escape`/`dismiss_on_outside_press` 默认
/// true；关闭协议：设了 on_dismiss 只发 on_dismiss(reason)，否则发 on_open_change(false)；打开只走
/// on_open_change(true)（由页面触发者/父层驱动）。标题/描述/关闭按钮/焦点陷阱/长内容滚动见限制。
#[allow(clippy::struct_excessive_bools)] // 契约布尔属性（open/show_close_button/dismiss_on_escape/dismiss_on_outside_press）逐个映射。
pub struct Dialog<M: Clone + 'static> {
    title: String,
    open: bool,
    description: Option<String>,
    body: Option<Element<M>>,
    actions: Vec<Element<M>>,
    size: DialogSize,
    show_close_button: bool,
    dismiss_on_escape: bool,
    dismiss_on_outside_press: bool,
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

impl<M: Clone + 'static> Dialog<M> {
    /// 用可见标题创建对话框：默认关闭、Md、不显示关闭按钮、Esc 与遮罩点击可关、无 body/actions。
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            open: false,
            description: None,
            body: None,
            actions: Vec::new(),
            size: DialogSize::Md,
            show_close_button: false,
            dismiss_on_escape: true,
            dismiss_on_outside_press: true,
            on_open_change: None,
            on_dismiss: None,
        }
    }

    /// 父层持有的打开状态（默认 false）。
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 可选可访问描述（纯文本；同时作为可见说明渲染，错误/焦点关系由 Modal 原语处理）。
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// 内容槽位（可缺省）。
    #[must_use]
    pub fn body(mut self, content: impl Into<Element<M>>) -> Self {
        self.body = Some(content.into());
        self
    }

    /// 操作槽位（可缺省；通常为 Button；按钮自行发 on_press，Dialog 不拦截/不重复发消息）。
    #[must_use]
    pub fn actions(mut self, actions: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self {
        self.actions = actions.into_iter().map(Into::into).collect();
        self
    }

    /// 宽度档（默认 Md；Sm/Md/Lg = 3/4/5 × space.10）。
    #[must_use]
    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// 是否显示标题行关闭按钮（默认 false；显示时名称「关闭」，点击发 CloseButton 关闭请求）。
    #[must_use]
    pub fn show_close_button(mut self, show: bool) -> Self {
        self.show_close_button = show;
        self
    }

    /// Esc 是否关闭（默认 true）。
    #[must_use]
    pub fn dismiss_on_escape(mut self, allow: bool) -> Self {
        self.dismiss_on_escape = allow;
        self
    }

    /// 点击遮罩是否关闭（默认 true；危险确认建议 false）。
    #[must_use]
    pub fn dismiss_on_outside_press(mut self, allow: bool) -> Self {
        self.dismiss_on_outside_press = allow;
        self
    }

    /// 打开/关闭请求映射：打开时发 `on_open_change(true)`；未设 `on_dismiss` 时关闭发
    /// `on_open_change(false)`。
    #[must_use]
    pub fn on_open_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open_change = Some(Rc::new(map));
        self
    }

    /// 带原因关闭请求映射（设了它时关闭只发 `on_dismiss(reason)`，不再发 `on_open_change(false)`）。
    #[must_use]
    pub fn on_dismiss(mut self, map: impl Fn(DismissReason) -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(map));
        self
    }
}

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into, clippy::too_many_lines)]
impl<M: Clone + 'static> Into<Element<M>> for Dialog<M> {
    /// 展开为 `Modal` 模态原语；空标题返回只带诊断的元素。内容由标题行（可选关闭按钮）、描述、
    /// body、actions 与零高宽度标尺组成。
    fn into(self) -> Element<M> {
        if self.title.trim().is_empty() {
            return Element::diagnostic(DIALOG_MISSING_TITLE);
        }
        let close_message = if let Some(map) = &self.on_dismiss {
            Some(map(DismissReason::CloseButton))
        } else {
            self.on_open_change.as_ref().map(|map| map(false))
        };
        let mut title_row = HStack::<M>::new()
            .gap(tokens::SPACE_2)
            .align(CrossAxis::Center)
            .child(Text::title(self.title.clone()));
        if self.show_close_button {
            let mut close = Pressable::<M>::new(|_| {
                Frame::<M>::row()
                    .width(SizeRule::fixed(tokens::HIT_MIN))
                    .height(SizeRule::fixed(tokens::HIT_MIN))
                    .justify(MainAxis::Center)
                    .align(CrossAxis::Center)
                    .radius(CONTROL_RADIUS)
                    .child(
                        IconGlyph::new(Icon::Close)
                            .size(IconSize::Sm)
                            .tone(TextTone::Secondary)
                            .decorative(true),
                    )
                    .into()
            })
            .role(Role::Button)
            .name("关闭")
            .focus_radius(CONTROL_RADIUS)
            .semantic_id("close");
            if let Some(message) = close_message {
                close = close.on_press(message);
            }
            title_row = title_row.child(close);
        }
        let mut content = Frame::<M>::column().gap(tokens::SPACE_3);
        content = content.child(width_ruler::<M>(self.size));
        content = content.child(title_row);
        if let Some(description) = self.description.clone() {
            content = content.child(
                Text::body(description)
                    .tone(TextTone::Secondary)
                    .wrap(gelv_ui::TextWrap::Word),
            );
        }
        if let Some(body) = self.body {
            content = content.child(body);
        }
        if !self.actions.is_empty() {
            let mut actions = HStack::<M>::new()
                .gap(tokens::SPACE_2)
                .align(CrossAxis::Center);
            for action in self.actions {
                actions = actions.child(action);
            }
            content = content.child(actions);
        }
        let mut modal = UiModal::new(self.title, content)
            .open(self.open)
            .show_close_button(self.show_close_button)
            .dismiss_on_escape(self.dismiss_on_escape)
            .dismiss_on_outside_press(self.dismiss_on_outside_press);
        if let Some(description) = self.description {
            modal = modal.description(description);
        }
        if let Some(map) = self.on_open_change {
            modal = modal.on_open_change(move |open| map(open));
        }
        if let Some(map) = self.on_dismiss {
            modal = modal.on_dismiss(move |reason| map(reason));
        }
        modal.into()
    }
}
