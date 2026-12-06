//! The Plan screen: placeholder until it is built. It already shows the hash
//! of the plan made on the Scan screen.

use crossterm::event::KeyEvent;
use kitx9_sweep_core::i18n::format;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::tui::app::{Action, App, Ctx, Screen, ScreenView};
use crate::tui::widgets;

#[derive(Debug, Default)]
pub struct PlanScreen;

impl ScreenView for PlanScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        widgets::coming_soon(frame, area, &app.theme, app.lang, Screen::Plan.label_key());
        if let Some(hash) = &app.plan_hash {
            let line = format(app.lang, "tui.plan.created", &[("hash", hash.as_str())]);
            let below = Rect {
                y: area.y + area.height / 2 + 2,
                height: 1,
                ..area
            };
            if below.y < area.y + area.height {
                frame.render_widget(
                    Paragraph::new(Line::styled(line, app.theme.ok())).alignment(Alignment::Center),
                    below,
                );
            }
        }
    }

    fn handle_key(&mut self, _key: KeyEvent, _ctx: &mut Ctx) -> Action {
        Action::Unhandled
    }
}
