//! Arena 的交互状态机（不依赖 iced 运行时，便于无头基准与单元测试复用）。

use gelv_theme::ThemeProfile;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use crate::model::{
    ActiveField, CAPTURE_MAX, COMMANDS, Focus, Model, Scene, TOTAL_MAILS, command_action,
};
use crate::page::Message;
use crate::theme::{ArenaTheme, next_profile};
use crate::tokens;

/// 状态机产生的副作用动作（由真实窗口层转成 iced Task）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppAction {
    /// 无副作用。
    None,
    /// 把收件箱滚动到给定逻辑偏移。
    ScrollInbox(f32),
}

/// 交互应用的全部状态。
pub struct AppState {
    /// 四个 profile 的已预热主题（启动时准备一次）。
    pub themes: Vec<ArenaTheme>,
    /// 当前 profile 下标。
    pub theme_index: usize,
    /// 页面模型。
    pub model: Model,
    /// 事件日志（供脚本读取行为；不是产品日志）。
    pub events: Vec<String>,
}

impl AppState {
    /// 准备主题并构造初始状态。
    pub fn new(profile: ThemeProfile, scene: Scene) -> Result<Self, String> {
        let themes = ThemeProfile::ALL
            .iter()
            .map(|candidate| ArenaTheme::load(*candidate, 1.0, None))
            .collect::<Result<Vec<_>, _>>()?;
        let theme_index = ThemeProfile::ALL
            .iter()
            .position(|candidate| *candidate == profile)
            .unwrap_or(0);
        let mut model = if scene == Scene::Workspace {
            Model::new(&themes[theme_index])
        } else {
            Model::for_scene(&themes[theme_index], scene)
        };
        if scene == Scene::Workspace {
            model.capture.set("整理 M3 擂台记录".to_owned());
        }
        Ok(Self {
            themes,
            theme_index,
            model,
            events: Vec::new(),
        })
    }

    /// 当前主题。
    pub fn theme(&self) -> &ArenaTheme {
        &self.themes[self.theme_index]
    }

    /// 记录一个交互事件。
    pub fn log(&mut self, event: impl Into<String>) {
        self.events.push(event.into());
    }

    /// 处理一条消息，更新状态并返回副作用动作。
    pub fn apply(&mut self, message: Message) -> AppAction {
        match message {
            Message::CaptureChanged(text) => {
                self.model.active_field = ActiveField::Capture;
                self.model.focus = Focus::Capture;
                self.model.capture.set(text);
                AppAction::None
            }
            Message::CaptureSubmit => {
                let value = self.model.capture.value.trim().to_owned();
                if !value.is_empty() {
                    self.model.thoughts.insert(0, value);
                    self.model.thoughts.truncate(CAPTURE_MAX);
                    self.model.capture.set(String::new());
                    self.log("capture_submitted");
                }
                AppAction::None
            }
            Message::ReplyChanged(text) => {
                self.model.active_field = ActiveField::Reply;
                self.model.focus = Focus::Reply;
                self.model.reply.set(text);
                AppAction::None
            }
            Message::ReplySubmit => {
                let value = self.model.reply.value.trim().to_owned();
                if !value.is_empty() {
                    self.log(format!("reply_submitted: {value}"));
                    self.model.reply.set(String::new());
                }
                AppAction::None
            }
            Message::SelectMail(index) => {
                self.model.selected_mail = index.min(TOTAL_MAILS - 1);
                self.model.popover_open = false;
                self.model.focus = Focus::Row(self.model.selected_mail);
                self.log(format!("mail_selected: {}", self.model.selected_mail));
                AppAction::None
            }
            Message::OpenPalette => {
                self.model.palette_open = true;
                self.model.palette_query.clear();
                self.model.palette_selected = 0;
                self.model.focus = Focus::PaletteQuery;
                self.log("palette_opened");
                AppAction::None
            }
            Message::ClosePalette => {
                self.model.palette_open = false;
                self.model.focus = Focus::None;
                self.log("palette_closed");
                AppAction::None
            }
            Message::PaletteQuery(query) => {
                self.model.palette_query = query;
                self.model.palette_selected = 0;
                AppAction::None
            }
            Message::PaletteUp => {
                if self.model.palette_selected == 0 {
                    self.model.palette_selected = COMMANDS.len() - 1;
                } else {
                    self.model.palette_selected -= 1;
                }
                AppAction::None
            }
            Message::PaletteDown => {
                self.model.palette_selected = (self.model.palette_selected + 1) % COMMANDS.len();
                AppAction::None
            }
            Message::PalettePick(index) => {
                self.model.palette_selected = index.min(COMMANDS.len() - 1);
                self.palette_submit()
            }
            Message::PaletteSubmit => self.palette_submit(),
            Message::OpenModal => {
                self.model.modal_open = true;
                self.model.focus = Focus::ModalCancel;
                self.log("modal_opened");
                AppAction::None
            }
            Message::CloseModal => {
                self.model.modal_open = false;
                self.model.focus = Focus::None;
                self.log("modal_closed");
                AppAction::None
            }
            Message::ConfirmDelete => {
                self.model.modal_open = false;
                self.model.focus = Focus::None;
                self.log(format!("mail_deleted: {}", self.model.selected_mail));
                AppAction::None
            }
            Message::TogglePopover => {
                self.model.popover_open = !self.model.popover_open;
                self.model.focus = if self.model.popover_open {
                    Focus::TagButton
                } else {
                    Focus::None
                };
                self.log("popover_toggled");
                AppAction::None
            }
            Message::ClosePopover => {
                self.model.popover_open = false;
                self.model.focus = Focus::None;
                self.log("popover_closed");
                AppAction::None
            }
            Message::Scrolled(offset) => {
                self.model.inbox_offset = offset;
                AppAction::None
            }
            Message::Key(key, modifiers) => self.handle_key(&key, modifiers),
            Message::Noop => AppAction::None,
        }
    }

    fn palette_submit(&mut self) -> AppAction {
        let action = command_action(self.model.palette_selected);
        self.model.palette_open = false;
        self.model.focus = Focus::None;
        self.log(format!("command: {action}"));
        match action {
            "jump-inbox" => {
                self.model.inbox_offset = 0.0;
                AppAction::ScrollInbox(0.0)
            }
            "focus-capture" => {
                self.model.focus = Focus::Capture;
                AppAction::None
            }
            "next-profile" => {
                let next = next_profile(self.theme().profile);
                if let Some(index) = ThemeProfile::ALL
                    .iter()
                    .position(|candidate| *candidate == next)
                {
                    self.theme_index = index;
                    let theme = self.themes[index].clone();
                    self.model.set_profile(&theme);
                    self.log(format!("profile_changed: {}", next.name()));
                }
                AppAction::None
            }
            "open-modal" => {
                self.model.modal_open = true;
                self.model.focus = Focus::ModalCancel;
                AppAction::None
            }
            "jump-9000" => {
                let row_height = self.theme().dp(tokens::CONTROL_LG)
                    + self.theme().dp(tokens::SPACE_6)
                    + self.theme().dp(tokens::SPACE_1);
                let offset = 9000.0 * row_height;
                self.model.inbox_offset = offset;
                self.model.selected_mail = 9002;
                AppAction::ScrollInbox(offset)
            }
            "toggle-popover" => {
                self.model.popover_open = true;
                self.model.focus = Focus::TagButton;
                AppAction::None
            }
            _ => AppAction::None,
        }
    }

    fn handle_key(&mut self, key: &Key, modifiers: Modifiers) -> AppAction {
        let command = modifiers.command();
        let shift = modifiers.shift();

        if command
            && matches!(key, Key::Character(character) if character.eq_ignore_ascii_case("k"))
        {
            if self.model.palette_open {
                return self.apply(Message::ClosePalette);
            }
            return self.apply(Message::OpenPalette);
        }
        if command
            && matches!(key, Key::Character(character) if character.eq_ignore_ascii_case("z"))
        {
            self.undo_redo(shift);
            return AppAction::None;
        }
        if command
            && matches!(key, Key::Character(character) if character.eq_ignore_ascii_case("y"))
        {
            self.undo_redo(true);
            return AppAction::None;
        }

        match key {
            Key::Named(Named::Escape) => {
                if self.model.modal_open {
                    self.model.modal_open = false;
                    self.model.focus = Focus::None;
                    self.log("escape_modal");
                } else if self.model.palette_open {
                    self.model.palette_open = false;
                    self.model.focus = Focus::None;
                    self.log("escape_palette");
                } else if self.model.popover_open {
                    self.model.popover_open = false;
                    self.model.focus = Focus::None;
                    self.log("escape_popover");
                }
                AppAction::None
            }
            Key::Named(Named::ArrowUp) if self.model.palette_open => self.apply(Message::PaletteUp),
            Key::Named(Named::ArrowDown) if self.model.palette_open => {
                self.apply(Message::PaletteDown)
            }
            _ => AppAction::None,
        }
    }

    /// 自建的撤销/重做：只作用于最近活动的输入框；不合并连续键入。
    fn undo_redo(&mut self, redo: bool) {
        let active = self.model.active_field;
        let changed = match active {
            ActiveField::Capture => {
                if redo {
                    self.model.capture.redo()
                } else {
                    self.model.capture.undo()
                }
            }
            ActiveField::Reply => {
                if redo {
                    self.model.reply.redo()
                } else {
                    self.model.reply.undo()
                }
            }
        };
        if changed {
            self.log(if redo { "redo" } else { "undo" });
        }
    }
}
