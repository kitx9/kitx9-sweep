//! One file per screen. See `app.rs` for how to add one.

mod approve;
mod plan;
mod runs;
mod scan;

use super::app::{Screen, ScreenView};

pub use approve::ApproveScreen;
pub use plan::PlanScreen;
pub use runs::RunsScreen;
pub use scan::ScanScreen;

#[derive(Debug, Default)]
pub struct Screens {
    pub scan: ScanScreen,
    pub plan: PlanScreen,
    pub approve: ApproveScreen,
    pub runs: RunsScreen,
}

impl Screens {
    pub fn get(&self, screen: Screen) -> &dyn ScreenView {
        match screen {
            Screen::Scan => &self.scan,
            Screen::Plan => &self.plan,
            Screen::Approve => &self.approve,
            Screen::Runs => &self.runs,
        }
    }

    pub fn get_mut(&mut self, screen: Screen) -> &mut dyn ScreenView {
        match screen {
            Screen::Scan => &mut self.scan,
            Screen::Plan => &mut self.plan,
            Screen::Approve => &mut self.approve,
            Screen::Runs => &mut self.runs,
        }
    }
}
