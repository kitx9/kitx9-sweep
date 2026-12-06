//! The Approve screen: placeholder until it is built.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;

use crate::tui::app::{Action, App, Ctx, Screen, ScreenView};
use crate::tui::widgets;

#[derive(Debug, Default)]
pub struct ApproveScreen;

impl ScreenView for ApproveScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        widgets::coming_soon(
            frame,
            area,
            &app.theme,
            app.lang,
            Screen::Approve.label_key(),
        );
    }

    fn handle_key(&mut self, _key: KeyEvent, _ctx: &mut Ctx) -> Action {
        Action::Unhandled
    }
}
