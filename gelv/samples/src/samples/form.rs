//! 设置/表单页薄样例（engineering-foundation `4.5：验证输入、校验、加载与提交）。
//!
//! 只用 `gelv_components` 的公开组件与 `gelv_ui` 的公开原语组合：`Surface`/`VStack`/`HStack`/`Text` 排版，
//! `TextField`/`TextArea` 绑定父层持有的 `TextInputState`（`on_change` 无载荷，update 读 `state.text()` 校验），
//! `Select`（`Digest` 值 + `open` 父层持有）与 `RadioGroup`（`Plan`）、`Switch`/`Checkbox` 受控状态，
//! `Button` 提交/恢复默认（保存中 loading + 全部字段 disabled 阻止重复提交），`ToastHost` 反馈校验失败/成功/失败。
//!
//! 校验：显示名称必填且去空白后 1..=32 个字符；备注可选、最多 120 个字符；摘要频率必选。错误非空即 invalid
//! 并取代说明；修改对应字段后在已有错误时即时重校验。保存：校验通过后进入 `saving`（按钮 loading、字段禁用），
//! 显示名称去首尾空白规范化；异步完成由页面再投递 `Msg::Saved`（成功，成功 Toast 带「撤销」动作）或
//! `Msg::SaveFailed`（失败 Toast）。「撤销」恢复保存前快照（含未去空白的名称、备注、频率、提醒方式与开关）。
//!
//! Toast 宿主状态用 UI 线程 `thread_local` 持有（`ToastHostState` 基于 `Rc` 非 `Send`；样例的 `FormState` 保持
//! `Send` 以便真实窗口 `ViewSession` 测试直接持有页面状态；`toast_state()` 只应在 UI 线程调用）。真实应用中也可由
//! 页面把 `ToastHostState` 放进页面状态，只要页面不经 `ViewSession` 跨线程驱动。

#![allow(
    clippy::struct_excessive_bools,
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    clippy::doc_markdown
)]

use std::cell::RefCell;

use gelv_components::{
    Button, Checkbox, ControlSize, Element, HStack, RadioGroup, RadioGroupDirection, RadioOption,
    Select, SelectOption, SizeRule, Spacer, Surface, Switch, Text, TextArea, TextAreaHeight,
    TextField, TextInputState, TextTone, Toast, ToastEndReason, ToastHost, ToastHostState, ToastId,
    VStack, box_model::FillWeight, tokens,
};

/// 显示名称最大字符数（按用户感知字符 `chars().count()`）。
pub const NAME_MAX_CHARS: usize = 32;
/// 备注最大字符数。
pub const NOTES_MAX_CHARS: usize = 120;
/// 显示名称为空的校验错误（错误表文本）。
pub const NAME_REQUIRED: &str = "显示名称不能为空";
/// 摘要频率未选的校验错误。
pub const DIGEST_REQUIRED: &str = "请选择摘要频率";
/// 校验失败 Toast 文案。
pub const INVALID_TOAST: &str = "请检查表单中的错误";
/// 保存成功 Toast 文案。
pub const SAVED_TOAST: &str = "设置已保存";
/// 保存失败 Toast 文案。
pub const SAVE_FAILED_TOAST: &str = "保存失败，请重试";

/// 摘要发送频率（Select 的示例值类型：Clone + PartialEq + 'static）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    /// 立即发送。
    Immediately,
    /// 每日汇总。
    Daily,
    /// 每周汇总。
    Weekly,
}

/// 提醒方式（RadioGroup 的示例值类型：Clone + PartialEq + 'static）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// 全部通知。
    All,
    /// 仅提及我的。
    Mentions,
    /// 不提醒。
    None,
}

/// 页面消息：控件事件、提交生命周期（`Save`/`Saved`/`SaveFailed`）、撤销/重置与 Toast 移除回调。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// 显示名称草稿变化（无载荷；update 读 `state.name.text()`）。
    NameChanged,
    /// 备注草稿变化（无载荷；update 读 `state.notes.text()`）。
    NotesChanged,
    /// Select 提交了不同的摘要频率。
    DigestChanged(Digest),
    /// Select 的打开状态请求（页面写回 `digest_open`；运行时经 `on_open_change` 转发打开/关闭请求）。
    DigestOpenChanged(bool),
    /// RadioGroup 选择提醒方式。
    PlanChanged(Plan),
    /// 「新邮件通知」开关切换。
    NotificationsChanged(bool),
    /// 「播放提示音」复选切换。
    SoundChanged(bool),
    /// 点击「保存」：校验；通过则进入 `saving`（loading），失败则显示错误与危险 Toast。
    Save,
    /// 异步保存成功（真实应用在异步完成后投递；样例由测试/页面投递）：结束 loading 并弹成功 Toast（动作「撤销」）。
    Saved,
    /// 异步保存失败：结束 loading 并弹危险 Toast。
    SaveFailed,
    /// 成功 Toast 的「撤销」动作：恢复保存前快照。
    Undo,
    /// 「恢复默认」：恢复默认值并清除错误/加载态。
    Reset,
    /// Toast 宿主的移除回调（记录最后结束原因）。
    ToastRemoved(ToastId, ToastEndReason),
}

/// 保存前快照（撤销用）。
#[derive(Clone)]
struct SavedValues {
    name: String,
    notes: String,
    digest: Option<Digest>,
    plan: Option<Plan>,
    notifications: bool,
    sound: bool,
}

/// 设置/表单页父层状态（全部由页面持有；Send 以便真实窗口 `ViewSession` 测试持有）。
#[derive(Clone)]
pub struct FormState {
    /// 显示名称单行文本句柄（`TextField` 绑定）。
    pub name: TextInputState,
    /// 备注多行文本句柄（`TextArea` 绑定）。
    pub notes: TextInputState,
    /// 摘要频率当前值（Select 的 `value`）。
    pub digest: Option<Digest>,
    /// 摘要频率下拉是否展开（Select 的 `open`，父层持有）。
    pub digest_open: bool,
    /// 提醒方式当前值（RadioGroup 的 `value`）。
    pub plan: Option<Plan>,
    /// 「新邮件通知」开关（Switch `checked`）。
    pub notifications: bool,
    /// 「播放提示音」复选（Checkbox `checked`）。
    pub sound: bool,
    /// 保存中（按钮 loading、字段 disabled，阻止重复提交）。
    pub saving: bool,
    /// 显示名称错误（非空即 invalid，错误取代说明）。
    pub name_error: Option<String>,
    /// 备注错误（超长）。
    pub notes_error: Option<String>,
    /// 摘要频率错误（未选）。
    pub digest_error: Option<String>,
    /// 成功保存次数（页面计数，非组件状态）。
    pub submitted: u32,
    /// 最近一次 Toast 结束记录（由 `ToastHost::on_remove` 消息写入；供测试观察）。
    pub last_toast_end: Option<(ToastId, ToastEndReason)>,
    /// 保存前快照（「撤销」动作恢复用；私有，外部经 `FormState::default()` 构造）。
    backup: Option<SavedValues>,
}

impl Default for FormState {
    fn default() -> Self {
        Self {
            name: TextInputState::single_line(),
            notes: TextInputState::multiline(),
            digest: None,
            digest_open: false,
            plan: Some(Plan::All),
            notifications: true,
            sound: false,
            saving: false,
            name_error: None,
            notes_error: None,
            digest_error: None,
            submitted: 0,
            last_toast_end: None,
            backup: None,
        }
    }
}

thread_local! {
    /// UI 线程持有的 Toast 投递句柄（`ToastHostState` 基于 `Rc` 非 `Send`；见模块文档）。
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

/// 取当前 UI 线程的 Toast 投递句柄（首次调用创建；样例的视图与 update 在同一 UI 线程使用）。
#[must_use]
pub fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

/// 校验显示名称：去首尾空白后不能为空且不超过 `NAME_MAX_CHARS` 个字符；返回可读错误文本。
#[must_use]
pub fn validate_name(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(NAME_REQUIRED.to_owned());
    }
    if trimmed.chars().count() > NAME_MAX_CHARS {
        return Some(format!("显示名称最多 {NAME_MAX_CHARS} 个字符"));
    }
    None
}

/// 校验备注：不超过 `NOTES_MAX_CHARS` 个字符（空备注合法）。
#[must_use]
pub fn validate_notes(text: &str) -> Option<String> {
    if text.chars().count() > NOTES_MAX_CHARS {
        Some(format!("备注最多 {NOTES_MAX_CHARS} 个字符"))
    } else {
        None
    }
}

/// 校验摘要频率：必须已选（`Some`）。
#[must_use]
pub fn validate_digest(digest: Option<Digest>) -> Option<String> {
    if digest.is_some() {
        None
    } else {
        Some(DIGEST_REQUIRED.to_owned())
    }
}

/// 页面 update：处理控件事件、保存生命周期与 Toast 动作（纯状态变更，不执行异步；异步由页面在完成后投递 `Saved`/`SaveFailed`）。
pub fn update(state: &mut FormState, message: Msg) {
    match message {
        Msg::NameChanged => {
            // 仅在已有错误时即时重校验（首次错误由「保存」产生），避免输入过程中过早报错。
            if state.name_error.is_some() {
                state.name_error = validate_name(&state.name.text());
            }
        }
        Msg::NotesChanged => {
            if state.notes_error.is_some() {
                state.notes_error = validate_notes(&state.notes.text());
            }
        }
        Msg::DigestChanged(digest) => {
            state.digest = Some(digest);
            state.digest_error = None;
            // Select 提交不同值时只发 on_change（单消息限制，见组件 notes）；页面在 update 同时关闭列表。
            state.digest_open = false;
        }
        Msg::DigestOpenChanged(open) => state.digest_open = open,
        Msg::PlanChanged(plan) => state.plan = Some(plan),
        Msg::NotificationsChanged(checked) => state.notifications = checked,
        Msg::SoundChanged(checked) => state.sound = checked,
        Msg::Save => {
            if state.saving {
                return; // 保存中不重复提交（按钮也 loading/disabled）。
            }
            let name_error = validate_name(&state.name.text());
            let notes_error = validate_notes(&state.notes.text());
            let digest_error = validate_digest(state.digest);
            state.name_error.clone_from(&name_error);
            state.notes_error.clone_from(&notes_error);
            state.digest_error.clone_from(&digest_error);
            if name_error.is_some() || notes_error.is_some() || digest_error.is_some() {
                toast_state().push(Toast::danger(INVALID_TOAST).dismissible(true));
                return;
            }
            // 校验通过：记录保存前快照（撤销恢复未规范化值），进入加载并规范化显示名称。
            state.backup = Some(SavedValues {
                name: state.name.text(),
                notes: state.notes.text(),
                digest: state.digest,
                plan: state.plan,
                notifications: state.notifications,
                sound: state.sound,
            });
            state.saving = true;
            let trimmed = state.name.text().trim().to_owned();
            if trimmed != state.name.text() {
                state.name.set_text(trimmed);
            }
        }
        Msg::Saved => {
            if state.saving {
                state.saving = false;
                state.submitted = state.submitted.saturating_add(1);
                toast_state().push(
                    Toast::success(SAVED_TOAST)
                        .action("撤销", Msg::Undo)
                        .dismissible(true),
                );
            }
        }
        Msg::SaveFailed => {
            if state.saving {
                state.saving = false;
                toast_state().push(Toast::danger(SAVE_FAILED_TOAST).dismissible(true));
            }
        }
        Msg::Undo => {
            if let Some(backup) = state.backup.take() {
                state.name.set_text(backup.name);
                state.notes.set_text(backup.notes);
                state.digest = backup.digest;
                state.plan = backup.plan;
                state.notifications = backup.notifications;
                state.sound = backup.sound;
                state.digest_open = false;
                state.saving = false;
                state.name_error = None;
                state.notes_error = None;
                state.digest_error = None;
            }
        }
        Msg::Reset => {
            state.name.set_text("");
            state.notes.set_text("");
            state.digest = None;
            state.digest_open = false;
            state.plan = Some(Plan::All);
            state.notifications = true;
            state.sound = false;
            state.saving = false;
            state.name_error = None;
            state.notes_error = None;
            state.digest_error = None;
            state.backup = None;
        }
        Msg::ToastRemoved(id, reason) => state.last_toast_end = Some((id, reason)),
    }
}

/// 设置/表单页视图：`Surface::raised` 卡片内 [标题/说明 → 显示名称 TextField → 备注 TextArea → 摘要频率 Select →
/// 提醒方式 RadioGroup → 新邮件通知 Switch → 播放提示音 Checkbox → 操作行（恢复默认/保存）→ ToastHost]。
#[must_use]
pub fn form_page(state: &FormState) -> Element<Msg> {
    let disabled = state.saving;
    let title = Text::title("偏好设置");
    let intro = Text::body("调整通知方式与摘要频率；保存后立即生效。").tone(TextTone::Secondary);

    let name_field = TextField::new("显示名称", state.name.clone())
        .description(format!("必填；最多 {NAME_MAX_CHARS} 个字符"))
        .error(state.name_error.clone())
        .placeholder("例如：理与念")
        .required(true)
        .disabled(disabled)
        .size(ControlSize::Md)
        .show_label(true)
        .on_change(Msg::NameChanged);

    let notes_field = TextArea::new("备注", state.notes.clone())
        .description(format!("可选；最多 {NOTES_MAX_CHARS} 个字符"))
        .error(state.notes_error.clone())
        .placeholder("补充说明（可留空）")
        .height(TextAreaHeight::auto_grow(2, 5))
        .disabled(disabled)
        .size(ControlSize::Md)
        .show_label(true)
        .on_change(Msg::NotesChanged);

    let digest_select = Select::new(
        "摘要频率",
        state.digest,
        [
            SelectOption::new(Digest::Immediately, "立即发送"),
            SelectOption::new(Digest::Daily, "每日汇总"),
            SelectOption::new(Digest::Weekly, "每周汇总"),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要的发送节奏")
    .error(state.digest_error.clone())
    .required(true)
    .disabled(disabled)
    .size(ControlSize::Md)
    .show_label(true)
    .open(state.digest_open)
    .on_change(Msg::DigestChanged)
    .on_open_change(Msg::DigestOpenChanged);

    let plan_group = RadioGroup::new(
        "提醒方式",
        state.plan,
        [
            RadioOption::new(Plan::All, "全部通知"),
            RadioOption::new(Plan::Mentions, "仅提及我的"),
            RadioOption::new(Plan::None, "不提醒"),
        ],
    )
    .description("选择哪些消息需要提醒")
    .required(true)
    .disabled(disabled)
    .direction(RadioGroupDirection::Vertical)
    .size(ControlSize::Md)
    .on_change(Msg::PlanChanged);

    let notifications = Switch::new("新邮件通知")
        .checked(state.notifications)
        .disabled(disabled)
        .size(ControlSize::Md)
        .on_change(Msg::NotificationsChanged);

    let sound = Checkbox::new("播放提示音")
        .checked(state.sound)
        .disabled(disabled)
        .size(ControlSize::Md)
        .on_change(Msg::SoundChanged);

    let actions = HStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .align(gelv_components::CrossAxis::Center)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Spacer::new())
        .child(
            Button::secondary("恢复默认")
                .size(ControlSize::Md)
                .disabled(disabled)
                .on_press(Msg::Reset),
        )
        .child(
            Button::primary("保存")
                .size(ControlSize::Md)
                .loading(state.saving)
                .disabled(disabled)
                .on_press(Msg::Save),
        );

    let toggles = Surface::flat()
        .padding(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::label("通知偏好"))
                .child(notifications)
                .child(sound),
        );

    let body = VStack::<Msg>::new()
        .gap(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(title)
        .child(intro)
        .child(name_field)
        .child(notes_field)
        .child(digest_select)
        .child(plan_group)
        .child(toggles)
        .child(actions)
        .child(ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved));

    Surface::raised()
        .padding(tokens::SPACE_6)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(body)
        .into()
}
