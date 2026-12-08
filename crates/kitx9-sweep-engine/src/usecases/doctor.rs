//! `doctor`: environment checks, shared by every surface.

use std::path::Path;

use kitx9_sweep_core::i18n::{LangSource, format, format_plural, text};
use kitx9_sweep_core::output::{DoctorCheckCode, DoctorCheckStatus, DoctorCheckView, DoctorView};
use kitx9_sweep_core::{Lang, PolicyState, SCHEMA_VERSION, schema_tag};
use kitx9_sweep_rules::Var;

use crate::Engine;
use crate::ports::{FullDiskAccessStatus, LocalSnapshotsStatus, StateDirProbe};

/// Home volume usage percentage at or above which `doctor` emits a warning.
pub const HOME_VOLUME_WARN_PERCENT: u64 = 93;

/// Total and free bytes of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VolumeSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// Inputs to the checks, separated so they can be unit-tested deterministically.
#[derive(Debug, Clone)]
struct ProbeInputs {
    full_disk_access: Option<FullDiskAccessStatus>,
    local_snapshots: Option<LocalSnapshotsStatus>,
    state_dir_check: StateDirProbe,
    home_volume: Result<VolumeSpace, String>,
}

/// Size, free space and mount point of the volume holding the home folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeDiskSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub mount: std::path::PathBuf,
}

impl Engine {
    /// The home volume's size, free space and mount point, as the OS reports
    /// them. Read-only.
    pub fn home_disk_space(&self) -> Result<HomeDiskSpace, crate::EngineError> {
        let home = self.home_or_state_dir();
        let space = self
            .home_volume_space()
            .map_err(|e| crate::EngineError::Port(crate::PortError::Io(e)))?;
        // The mount point is only a label: without it, name the folder asked
        // about rather than lose the sizes.
        let mount = self.ports().fs.volume_mount_point(&home).unwrap_or(home);
        Ok(HomeDiskSpace {
            total_bytes: space.total_bytes,
            free_bytes: space.free_bytes,
            mount,
        })
    }

    fn home_or_state_dir(&self) -> std::path::PathBuf {
        self.vars()
            .get(Var::Home)
            .cloned()
            .unwrap_or_else(|| self.state_dir())
    }

    /// The home volume's total and free bytes, as the OS reports them.
    pub(crate) fn home_volume_space(&self) -> Result<VolumeSpace, String> {
        let home = self.home_or_state_dir();
        let fs = &self.ports().fs;
        let total_bytes = fs.volume_total_bytes(&home).map_err(|e| e.to_string())?;
        let free_bytes = fs.volume_free_bytes(&home).map_err(|e| e.to_string())?;
        Ok(VolumeSpace {
            total_bytes,
            free_bytes,
        })
    }

    fn probe_inputs(&self, state_dir: &Path) -> ProbeInputs {
        let host = &self.ports().host;
        ProbeInputs {
            full_disk_access: host.full_disk_access(),
            local_snapshots: host.local_snapshots(),
            state_dir_check: host.probe_state_dir(state_dir),
            home_volume: self.home_volume_space(),
        }
    }

    /// The environment checks, messages rendered in `lang`. The exit code
    /// follows from the view: see [`DoctorView::exit_code`].
    pub fn doctor(&self, lang: Lang, lang_source: LangSource) -> DoctorView {
        let state_dir = self.state_dir();
        let mut checks = evaluate_checks(&self.probe_inputs(&state_dir), &state_dir, lang);
        checks.push(auto_approve_check(self.policy_status().state, lang));
        DoctorView {
            schema: schema_tag("doctor"),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            os: self.os(),
            lang,
            lang_source,
            state_dir: state_dir.display().to_string(),
            config_dir: self.ports().host.config_dir().display().to_string(),
            schema_version: SCHEMA_VERSION,
            checks,
        }
    }
}

/// The auto-approve policy: off and on are fine; an expired policy or a
/// `policy.json` that cannot be read is a warning (both cover nothing).
fn auto_approve_check(state: PolicyState, lang: Lang) -> DoctorCheckView {
    let (status, key) = match state {
        PolicyState::Off => (DoctorCheckStatus::Ok, "doctor.check.auto_approve.off"),
        PolicyState::On => (DoctorCheckStatus::Ok, "doctor.check.auto_approve.on"),
        PolicyState::Expired => (DoctorCheckStatus::Warn, "doctor.check.auto_approve.expired"),
        PolicyState::Invalid => (DoctorCheckStatus::Warn, "doctor.check.auto_approve.invalid"),
    };
    DoctorCheckView {
        code: DoctorCheckCode::AutoApprove,
        status,
        message: text(lang, key),
        remediation: (status == DoctorCheckStatus::Warn)
            .then(|| text(lang, "doctor.check.auto_approve.howto")),
    }
}

fn evaluate_checks(probes: &ProbeInputs, state_dir: &Path, lang: Lang) -> Vec<DoctorCheckView> {
    let mut checks = Vec::new();

    if let Some(fda) = probes.full_disk_access {
        let check = match fda {
            FullDiskAccessStatus::Granted => DoctorCheckView {
                code: DoctorCheckCode::FullDiskAccess,
                status: DoctorCheckStatus::Ok,
                message: text(lang, "doctor.check.full_disk_access.ok"),
                remediation: None,
            },
            FullDiskAccessStatus::Denied => DoctorCheckView {
                code: DoctorCheckCode::FullDiskAccess,
                status: DoctorCheckStatus::Fail,
                message: text(lang, "doctor.check.full_disk_access.missing"),
                remediation: Some(text(lang, "doctor.check.full_disk_access.howto")),
            },
            FullDiskAccessStatus::Unknown => DoctorCheckView {
                code: DoctorCheckCode::FullDiskAccess,
                status: DoctorCheckStatus::Warn,
                message: text(lang, "doctor.check.full_disk_access.unknown"),
                remediation: None,
            },
        };
        checks.push(check);
    }

    if let Some(ref snapshots) = probes.local_snapshots {
        let check = match snapshots {
            LocalSnapshotsStatus::None => DoctorCheckView {
                code: DoctorCheckCode::LocalSnapshots,
                status: DoctorCheckStatus::Ok,
                message: text(lang, "doctor.check.local_snapshots.none"),
                remediation: None,
            },
            LocalSnapshotsStatus::Present(count) => {
                let count_str = count.to_string();
                DoctorCheckView {
                    code: DoctorCheckCode::LocalSnapshots,
                    status: DoctorCheckStatus::Warn,
                    message: format_plural(
                        lang,
                        "doctor.check.local_snapshots.present",
                        *count as u64,
                        &[("count", &count_str)],
                    ),
                    remediation: Some(text(lang, "doctor.check.local_snapshots.howto")),
                }
            }
            LocalSnapshotsStatus::Unavailable(detail) => DoctorCheckView {
                code: DoctorCheckCode::LocalSnapshots,
                status: DoctorCheckStatus::Warn,
                message: format(
                    lang,
                    "doctor.check.local_snapshots.unavailable",
                    &[("detail", detail)],
                ),
                remediation: None,
            },
        };
        checks.push(check);
    }

    let state_path = state_dir.display().to_string();
    let state_check = match &probes.state_dir_check {
        StateDirProbe::Writable => DoctorCheckView {
            code: DoctorCheckCode::StateDirWritable,
            status: DoctorCheckStatus::Ok,
            message: format(
                lang,
                "doctor.check.state_dir_writable.ok",
                &[("path", &state_path)],
            ),
            remediation: None,
        },
        StateDirProbe::Symlink => DoctorCheckView {
            code: DoctorCheckCode::StateDirWritable,
            status: DoctorCheckStatus::Fail,
            message: format(
                lang,
                "doctor.check.state_dir_writable.symlink",
                &[("path", &state_path)],
            ),
            remediation: Some(format(
                lang,
                "doctor.check.state_dir_writable.howto",
                &[("path", &state_path)],
            )),
        },
        StateDirProbe::NotDir => DoctorCheckView {
            code: DoctorCheckCode::StateDirWritable,
            status: DoctorCheckStatus::Fail,
            message: format(
                lang,
                "doctor.check.state_dir_writable.not_dir",
                &[("path", &state_path)],
            ),
            remediation: Some(format(
                lang,
                "doctor.check.state_dir_writable.howto",
                &[("path", &state_path)],
            )),
        },
        StateDirProbe::Unwritable(detail) => DoctorCheckView {
            code: DoctorCheckCode::StateDirWritable,
            status: DoctorCheckStatus::Fail,
            message: format(
                lang,
                "doctor.check.state_dir_writable.fail",
                &[("path", &state_path), ("detail", detail)],
            ),
            remediation: Some(format(
                lang,
                "doctor.check.state_dir_writable.howto",
                &[("path", &state_path)],
            )),
        },
    };
    checks.push(state_check);

    let volume_check = match &probes.home_volume {
        Ok(space) => evaluate_volume_space(*space, lang),
        Err(detail) => DoctorCheckView {
            code: DoctorCheckCode::HomeVolumeSpace,
            status: DoctorCheckStatus::Warn,
            message: format(
                lang,
                "doctor.check.home_volume_space.unavailable",
                &[("detail", detail)],
            ),
            remediation: None,
        },
    };
    checks.push(volume_check);

    checks
}

fn evaluate_volume_space(space: VolumeSpace, lang: Lang) -> DoctorCheckView {
    let used_bytes = space.total_bytes.saturating_sub(space.free_bytes);
    let is_low = space.total_bytes > 0
        && u128::from(used_bytes) * 100
            >= u128::from(space.total_bytes) * u128::from(HOME_VOLUME_WARN_PERCENT);
    let used_percent = if space.total_bytes == 0 {
        0
    } else {
        (u128::from(used_bytes) * 100 / u128::from(space.total_bytes)) as u64
    };
    let free = kitx9_sweep_core::display::size(space.free_bytes);
    let total = kitx9_sweep_core::display::size(space.total_bytes);
    let pct = used_percent.to_string();

    if is_low {
        DoctorCheckView {
            code: DoctorCheckCode::HomeVolumeSpace,
            status: DoctorCheckStatus::Warn,
            message: format(
                lang,
                "doctor.check.home_volume_space.low",
                &[("used_percent", &pct), ("free", &free), ("total", &total)],
            ),
            remediation: Some(text(lang, "doctor.check.home_volume_space.howto")),
        }
    } else {
        DoctorCheckView {
            code: DoctorCheckCode::HomeVolumeSpace,
            status: DoctorCheckStatus::Ok,
            message: format(
                lang,
                "doctor.check.home_volume_space.ok",
                &[("free", &free), ("total", &total), ("used_percent", &pct)],
            ),
            remediation: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use kitx9_sweep_core::ExitCode;

    fn view_of(checks: Vec<DoctorCheckView>) -> DoctorView {
        DoctorView {
            schema: schema_tag("doctor"),
            version: String::new(),
            os: kitx9_sweep_core::Os::Linux,
            lang: Lang::En,
            lang_source: LangSource::Default,
            state_dir: String::new(),
            config_dir: String::new(),
            schema_version: SCHEMA_VERSION,
            checks,
        }
    }

    fn ok_probes() -> ProbeInputs {
        ProbeInputs {
            full_disk_access: Some(FullDiskAccessStatus::Granted),
            local_snapshots: Some(LocalSnapshotsStatus::None),
            state_dir_check: StateDirProbe::Writable,
            home_volume: Ok(VolumeSpace {
                total_bytes: 100 * 1024 * 1024 * 1024,
                free_bytes: 40 * 1024 * 1024 * 1024,
            }),
        }
    }

    #[test]
    fn missing_fda_exits_77_with_howto() {
        let mut probes = ok_probes();
        probes.full_disk_access = Some(FullDiskAccessStatus::Denied);
        let checks = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
        let code = view_of(checks.clone()).exit_code();
        assert_eq!(code, ExitCode::NoPermission);
        assert_eq!(code.code(), 77);
        let fda = checks
            .iter()
            .find(|c| c.code == DoctorCheckCode::FullDiskAccess)
            .unwrap();
        assert_eq!(fda.status, DoctorCheckStatus::Fail);
        assert!(
            fda.remediation
                .as_deref()
                .unwrap()
                .contains("Full Disk Access")
        );
    }

    #[test]
    fn local_snapshots_present_is_warn_only() {
        let mut probes = ok_probes();
        probes.local_snapshots = Some(LocalSnapshotsStatus::Present(3));
        let checks = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
        let code = view_of(checks.clone()).exit_code();
        assert_eq!(code, ExitCode::Success);
        let snap = checks
            .iter()
            .find(|c| c.code == DoctorCheckCode::LocalSnapshots)
            .unwrap();
        assert_eq!(snap.status, DoctorCheckStatus::Warn);
        assert!(snap.message.contains('3'));
        assert!(snap.remediation.is_some());
    }

    #[test]
    fn home_volume_warns_at_93_percent_used() {
        let total = 1000 * 1024 * 1024;
        // 92% used -> OK
        let ok = evaluate_volume_space(
            VolumeSpace {
                total_bytes: total,
                free_bytes: 80 * 1024 * 1024,
            },
            Lang::En,
        );
        assert_eq!(ok.status, DoctorCheckStatus::Ok);
        assert!(ok.remediation.is_none());

        // 93% used -> WARN
        let warn = evaluate_volume_space(
            VolumeSpace {
                total_bytes: total,
                free_bytes: 70 * 1024 * 1024,
            },
            Lang::En,
        );
        assert_eq!(warn.status, DoctorCheckStatus::Warn);
        assert!(warn.message.contains("93%"));
        assert!(warn.remediation.is_some());
    }

    #[test]
    fn unwritable_state_dir_exits_1() {
        let mut probes = ok_probes();
        probes.state_dir_check = StateDirProbe::Unwritable("permission denied".into());
        let checks = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
        let code = view_of(checks.clone()).exit_code();
        assert_eq!(code, ExitCode::Error);
        let state = checks
            .iter()
            .find(|c| c.code == DoctorCheckCode::StateDirWritable)
            .unwrap();
        assert_eq!(state.status, DoctorCheckStatus::Fail);
        assert!(state.remediation.is_some());
    }

    #[test]
    fn symlink_state_dir_fails_with_remediation() {
        let mut probes = ok_probes();
        probes.state_dir_check = StateDirProbe::Symlink;
        let checks = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
        let code = view_of(checks.clone()).exit_code();
        assert_eq!(code, ExitCode::Error);
        let state = checks
            .iter()
            .find(|c| c.code == DoctorCheckCode::StateDirWritable)
            .unwrap();
        assert_eq!(state.status, DoctorCheckStatus::Fail);
        assert!(state.message.contains("symlink"));
        assert!(state.remediation.is_some());
    }

    #[test]
    fn non_macos_omits_macos_only_checks() {
        let probes = ProbeInputs {
            full_disk_access: None,
            local_snapshots: None,
            state_dir_check: StateDirProbe::Writable,
            home_volume: Ok(VolumeSpace {
                total_bytes: 100,
                free_bytes: 50,
            }),
        };
        let checks = evaluate_checks(&probes, &PathBuf::from("/tmp/state"), Lang::En);
        let code = view_of(checks.clone()).exit_code();
        assert_eq!(code, ExitCode::Success);
        let codes: Vec<_> = checks.iter().map(|c| c.code).collect();
        assert_eq!(
            codes,
            vec![
                DoctorCheckCode::StateDirWritable,
                DoctorCheckCode::HomeVolumeSpace,
            ]
        );
    }
}
