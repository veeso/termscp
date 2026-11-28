use tui_realm_stdlib::components::Input;
use tuirealm::command::{Cmd, Direction, Position};
use tuirealm::component::{AppComponent, Component};
use tuirealm::event::{Event, Key, KeyEvent, NoUserEvent};
use tuirealm::props::{
    AttrValue, Attribute, BorderType, Borders, Color, HorizontalAlignment, InputType, Style, Title,
};
use tuirealm::state::{State, StateValue};

use crate::ui::activities::filetransfer::{Msg, TransferMsg, UiMsg};

const LINK_TITLE: &str = "Symlink name";
const TARGET_TITLE: &str = "Symlink target (absolute or relative to the link)";

/// Popup asking first for the name of the symlink and then for the target it points to.
///
/// The target is prefilled with `default_target`, and it is submitted exactly as typed.
#[derive(Component)]
pub struct SymlinkPopup {
    component: Input,
    /// Target suggested once the name has been typed
    default_target: String,
    /// Name of the symlink; set once the first step is completed
    name: Option<String>,
}

impl SymlinkPopup {
    pub fn new(color: Color, default_target: String) -> Self {
        Self {
            default_target,
            name: None,
            component: Input::default()
                .borders(
                    Borders::default()
                        .color(color)
                        .modifiers(BorderType::Rounded),
                )
                .foreground(color)
                .input_type(InputType::Text)
                .placeholder(tuirealm::props::SpanStatic::styled(
                    "Symlink name",
                    Style::default().fg(Color::Rgb(128, 128, 128)),
                ))
                .title(Self::title(LINK_TITLE)),
        }
    }

    fn title(text: &'static str) -> Title {
        Title::from(text).alignment(HorizontalAlignment::Center)
    }

    /// Store the symlink name and ask for the target it points to
    fn ask_target(&mut self, name: String) {
        self.name = Some(name);
        self.attr(
            Attribute::Title,
            AttrValue::Title(Self::title(TARGET_TITLE)),
        );
        self.attr(
            Attribute::Value,
            AttrValue::String(self.default_target.clone()),
        );
    }
}

impl AppComponent<Msg, NoUserEvent> for SymlinkPopup {
    fn on(&mut self, ev: &Event<NoUserEvent>) -> Option<Msg> {
        match ev {
            Event::Keyboard(KeyEvent {
                code: Key::Left, ..
            }) => {
                self.perform(Cmd::Move(Direction::Left));
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Right, ..
            }) => {
                self.perform(Cmd::Move(Direction::Right));
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Home, ..
            }) => {
                self.perform(Cmd::GoTo(Position::Begin));
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent { code: Key::End, .. }) => {
                self.perform(Cmd::GoTo(Position::End));
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Delete, ..
            }) => {
                self.perform(Cmd::Cancel);
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Backspace,
                ..
            }) => {
                self.perform(Cmd::Delete);
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Char(ch),
                ..
            }) => {
                self.perform(Cmd::Type(*ch));
                Some(Msg::None)
            }
            Event::Keyboard(KeyEvent {
                code: Key::Enter, ..
            }) => match (self.state(), self.name.take()) {
                (State::Single(StateValue::String(name)), None) => {
                    self.ask_target(name);
                    Some(Msg::None)
                }
                (State::Single(StateValue::String(target)), Some(name)) => {
                    Some(Msg::Transfer(TransferMsg::CreateSymlink(name, target)))
                }
                _ => Some(Msg::None),
            },
            Event::Keyboard(KeyEvent { code: Key::Esc, .. }) => {
                Some(Msg::Ui(UiMsg::CloseSymlinkPopup))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod test {
    use pretty_assertions::assert_eq;

    use super::*;

    fn press(popup: &mut SymlinkPopup, code: Key) -> Option<Msg> {
        popup.on(&Event::Keyboard(KeyEvent::from(code)))
    }

    fn type_text(popup: &mut SymlinkPopup, text: &str) {
        for ch in text.chars() {
            press(popup, Key::Char(ch));
        }
    }

    #[test]
    fn should_ask_for_name_then_target_prefilled_with_selected_entry() {
        let mut popup = SymlinkPopup::new(Color::Reset, "/home/user/file.txt".to_string());
        type_text(&mut popup, "link");
        assert_eq!(press(&mut popup, Key::Enter), Some(Msg::None));
        // accepting the suggestion keeps the absolute path as is
        assert_eq!(
            press(&mut popup, Key::Enter),
            Some(Msg::Transfer(TransferMsg::CreateSymlink(
                "link".to_string(),
                "/home/user/file.txt".to_string()
            )))
        );
    }

    #[test]
    fn should_submit_relative_target_as_typed() {
        let mut popup = SymlinkPopup::new(Color::Reset, "/home/user/file.txt".to_string());
        type_text(&mut popup, "link");
        press(&mut popup, Key::Enter);
        // replace the suggestion
        for _ in 0.."/home/user/file.txt".len() {
            press(&mut popup, Key::Backspace);
        }
        type_text(&mut popup, "../other");
        assert_eq!(
            press(&mut popup, Key::Enter),
            Some(Msg::Transfer(TransferMsg::CreateSymlink(
                "link".to_string(),
                "../other".to_string()
            )))
        );
    }
}
