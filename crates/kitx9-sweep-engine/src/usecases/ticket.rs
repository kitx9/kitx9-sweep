//! The identity check shared by `undo` and `purge`.
//!
//! Trash names are reused: once an item kitx9-sweep trashed is gone, the
//! user's own later trash can land under the same name. A ticket's path is
//! therefore never enough; undo and purge act only when the object at
//! `trash_path` is the one recorded at trash time.

use std::path::Path;

use kitx9_sweep_core::{TicketSkipReason, TrashTicket};

use crate::{Engine, PortError};

/// What is at a ticket's `trash_path` now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TicketCheck {
    /// The object this tool trashed, unchanged.
    Ours,
    /// Nothing is there.
    Gone,
    /// Not provably ours: leave it alone.
    Skip(TicketSkipReason),
}

impl Engine {
    /// Compares the object at `ticket.trash_path` (read without following
    /// links) with the identity recorded at trash time. Fails closed: no
    /// recorded identity, or an unreadable one, is never [`TicketCheck::Ours`].
    pub(crate) fn check_ticket(&self, ticket: &TrashTicket) -> TicketCheck {
        let Some(expected) = ticket.identity else {
            return TicketCheck::Skip(TicketSkipReason::IdentityUnknown);
        };
        match self
            .ports()
            .fs
            .symlink_metadata(Path::new(&ticket.trash_path))
        {
            Ok(meta) if expected.same_object(&meta.identity) => TicketCheck::Ours,
            Ok(_) => TicketCheck::Skip(TicketSkipReason::IdentityMismatch),
            Err(PortError::NotFound(_)) => TicketCheck::Gone,
            Err(_) => TicketCheck::Skip(TicketSkipReason::IdentityUnreadable),
        }
    }
}
