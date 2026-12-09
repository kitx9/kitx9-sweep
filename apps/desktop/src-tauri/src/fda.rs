//! First-run Full Disk Access: the probe the sheet polls and the System
//! Settings pane it opens. macOS only; elsewhere the state is `not_applicable`.

use kitx9_sweep_platform::FullDiskAccessStatus;
use serde::Serialize;

/// The System Settings pane that lists Full Disk Access.
pub(crate) const SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// What the probe found, as the UI reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FullDiskAccessState {
    Granted,
    Denied,
    /// The probe could not tell (for example, no protected folder to try).
    Unknown,
    /// This system has no Full Disk Access.
    NotApplicable,
}

impl FullDiskAccessState {
    pub(crate) fn from_probe(status: Option<FullDiskAccessStatus>) -> Self {
        match status {
            Some(FullDiskAccessStatus::Granted) => Self::Granted,
            Some(FullDiskAccessStatus::Denied) => Self::Denied,
            Some(FullDiskAccessStatus::Unknown) => Self::Unknown,
            None => Self::NotApplicable,
        }
    }
}

/// Probes the host now. Reads only; changes nothing.
pub(crate) fn check() -> FullDiskAccessState {
    FullDiskAccessState::from_probe(kitx9_sweep_platform::check_full_disk_access())
}

/// Opens the Full Disk Access pane. Fails on systems that have none.
#[cfg(target_os = "macos")]
pub(crate) fn open_settings() -> Result<(), String> {
    std::process::Command::new("/usr/bin/open")
        .arg(SETTINGS_URL)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn open_settings() -> Result<(), String> {
    Err("Full Disk Access settings exist only on macOS".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_results_map_to_states() {
        use FullDiskAccessState as S;
        assert_eq!(
            S::from_probe(Some(FullDiskAccessStatus::Granted)),
            S::Granted
        );
        assert_eq!(S::from_probe(Some(FullDiskAccessStatus::Denied)), S::Denied);
        assert_eq!(
            S::from_probe(Some(FullDiskAccessStatus::Unknown)),
            S::Unknown
        );
        assert_eq!(S::from_probe(None), S::NotApplicable);
    }

    #[test]
    fn states_serialize_as_snake_case() {
        let json = serde_json::to_string(&FullDiskAccessState::NotApplicable).unwrap();
        assert_eq!(json, "\"not_applicable\"");
    }

    #[test]
    fn settings_url_targets_the_all_files_pane() {
        assert!(SETTINGS_URL.starts_with("x-apple.systempreferences:"));
        assert!(SETTINGS_URL.ends_with("Privacy_AllFiles"));
    }
}
