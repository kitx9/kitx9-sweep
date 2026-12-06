//! `kitx9-sweep tui`: the full-screen terminal interface.
//!
//! The TUI holds no cleaning logic: screens call engine use cases through
//! [`backend::TuiBackend`]. Layout:
//!
//! * `app.rs`: state, tab bar, help overlay, key routing, the `ScreenView` trait.
//! * `screens/`: one file per screen.
//! * `widgets.rs`, `theme.rs`: shared drawing helpers and colors.
//! * `backend.rs`: the engine seam (real and, in tests, fake).

// The foundation exposes API (backend methods, widgets, `Ctx` fields) that the
// Plan, Approve and Runs screens will use; it is not dead, only not used yet.
#![allow(dead_code)]

pub mod app;
pub mod backend;
pub mod screens;
pub mod theme;
pub mod widgets;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_approve;
#[cfg(test)]
mod tests_plan;
#[cfg(test)]
mod tests_runs;

use std::io::{self, IsTerminal};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use crossterm::event::{self, Event};
use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::{ExitCode, Lang};
use kitx9_sweep_engine::Engine;
use ratatui::DefaultTerminal;

use app::{App, AppEvent};
use backend::EngineBackend;
use theme::Theme;

/// How long the loop waits for a key before redrawing (spinner speed).
const TICK: Duration = Duration::from_millis(100);

/// Restores the terminal when dropped: on return, on error and on unwind.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

/// Runs the TUI on the real engine until the user quits.
pub fn run(engine: Engine, lang: Lang) -> ExitCode {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("{}", text(lang, "tui.not_tty"));
        return ExitCode::Error;
    }
    let (tx, rx) = mpsc::channel();
    let mut app = App::new(
        Arc::new(EngineBackend::new(engine)),
        lang,
        Theme::detect(),
        tx,
    );
    // `try_init` also installs a panic hook that restores the terminal
    // before the panic message prints.
    let terminal = match ratatui::try_init() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::Error;
        }
    };
    let _restore = Restore;
    match event_loop(terminal, &mut app, &rx) {
        Ok(()) => ExitCode::Success,
        Err(e) => {
            drop(_restore);
            eprintln!("{e}");
            ExitCode::Error
        }
    }
}

fn event_loop(
    mut terminal: DefaultTerminal,
    app: &mut App,
    rx: &Receiver<AppEvent>,
) -> io::Result<()> {
    app.start();
    while !app.should_quit {
        terminal.draw(|frame| app.render(frame))?;
        if event::poll(TICK)? {
            if let Event::Key(key) = event::read()? {
                app.handle_key(key);
            }
        }
        while let Ok(ev) = rx.try_recv() {
            app.handle_event(ev);
        }
        app.tick();
    }
    Ok(())
}
