//! Process exit codes. This is the only place they are defined; every
//! surface maps its result through [`ExitCode`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExitCode {
    /// 0: success.
    Success,
    /// 1: error.
    Error,
    /// 2: invalid command line.
    Usage,
    /// 3: partial success; some items were skipped at re-verification.
    Partial,
    /// 75 (EX_TEMPFAIL): waiting for human approval; retry later.
    ApprovalPending,
    /// 77 (EX_NOPERM): missing permission, usually Full Disk Access on macOS.
    NoPermission,
}

impl ExitCode {
    pub const ALL: [ExitCode; 6] = [
        ExitCode::Success,
        ExitCode::Error,
        ExitCode::Usage,
        ExitCode::Partial,
        ExitCode::ApprovalPending,
        ExitCode::NoPermission,
    ];

    pub const fn code(self) -> u8 {
        match self {
            ExitCode::Success => 0,
            ExitCode::Error => 1,
            ExitCode::Usage => 2,
            ExitCode::Partial => 3,
            ExitCode::ApprovalPending => 75,
            ExitCode::NoPermission => 77,
        }
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(c: ExitCode) -> Self {
        std::process::ExitCode::from(c.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_fixed() {
        let codes: Vec<u8> = ExitCode::ALL.iter().map(|c| c.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 75, 77]);
    }
}
