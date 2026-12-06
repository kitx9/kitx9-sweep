//! `kitx9-sweep doctor` checks and formatting.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::Path;

use kitx9_sweep_core::i18n::{LangSource, format, text};
use kitx9_sweep_core::output::{DoctorCheckCode, DoctorCheckStatus, DoctorCheckView, DoctorView};
use kitx9_sweep_core::{ExitCode, Lang, SCHEMA_VERSION, schema_tag};
use kitx9_sweep_platform::{FullDiskAccessStatus, LocalSnapshotsStatus, VolumeSpace};
use kitx9_sweep_rules::Var;

use crate::cli::Cli;
use crate::output;

/// Home volume usage percentage at or above which `doctor` emits a warning.
pub const HOME_VOLUME_WARN_PERCENT: u64 = 93;

/// Inputs to `doctor`, separated so checks can be unit-tested deterministically.
#[derive(Debug, Clone)]
struct ProbeInputs {
    full_disk_access: Option<FullDiskAccessStatus>,
    local_snapshots: Option<LocalSnapshotsStatus>,
    state_dir_check: StateDirProbe,
    home_volume: Result<VolumeSpace, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StateDirProbe {
    Writable,
    Symlink,
    NotDir,
    Unwritable(String),
}

pub fn run(cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    let state_dir = kitx9_sweep_platform::state_dir();
    let config_dir = kitx9_sweep_platform::config_dir();
    let home_dir = kitx9_sweep_platform::path_vars()
        .get(Var::Home)
        .cloned()
        .unwrap_or_else(|| state_dir.clone());

    let probes = ProbeInputs {
        full_disk_access: kitx9_sweep_platform::check_full_disk_access(),
        local_snapshots: kitx9_sweep_platform::check_local_snapshots(),
        state_dir_check: probe_state_dir(&state_dir),
        home_volume: kitx9_sweep_platform::volume_space(&home_dir).map_err(|e| e.to_string()),
    };

    let (checks, exit_code) = evaluate_checks(&probes, &state_dir, lang);
    let view = DoctorView {
        schema: schema_tag("doctor"),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: kitx9_sweep_platform::CURRENT_OS,
        lang,
        lang_source: source,
        state_dir: state_dir.display().to_string(),
        config_dir: config_dir.display().to_string(),
        schema_version: SCHEMA_VERSION,
        checks,
    };

    if cli.json {
        output::print_json(&view);
        return exit_code;
    }

    print_human(&view, lang, source);
    exit_code
}

fn evaluate_checks(
    probes: &ProbeInputs,
    state_dir: &Path,
    lang: Lang,
) -> (Vec<DoctorCheckView>, ExitCode) {
    let mut checks = Vec::new();
    let mut missing_fda = false;
    let mut any_failed = false;

    if let Some(fda) = probes.full_disk_access {
        let check = match fda {
            FullDiskAccessStatus::Granted => DoctorCheckView {
                code: DoctorCheckCode::FullDiskAccess,
                status: DoctorCheckStatus::Ok,
                message: text(lang, "doctor.check.full_disk_access.ok"),
                remediation: None,
            },
            FullDiskAccessStatus::Denied => {
                missing_fda = true;
                any_failed = true;
                DoctorCheckView {
                    code: DoctorCheckCode::FullDiskAccess,
                    status: DoctorCheckStatus::Fail,
                    message: text(lang, "doctor.check.full_disk_access.missing"),
                    remediation: Some(text(lang, "doctor.check.full_disk_access.howto")),
                }
            }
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
                    message: format(
                        lang,
                        "doctor.check.local_snapshots.present",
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
        StateDirProbe::Symlink => {
            any_failed = true;
            DoctorCheckView {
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
            }
        }
        StateDirProbe::NotDir => {
            any_failed = true;
            DoctorCheckView {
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
            }
        }
        StateDirProbe::Unwritable(detail) => {
            any_failed = true;
            DoctorCheckView {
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
            }
        }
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

    let exit_code = if missing_fda {
        ExitCode::NoPermission
    } else if any_failed {
        ExitCode::Error
    } else {
        ExitCode::Success
    };

    (checks, exit_code)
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
    let free = format_bytes(space.free_bytes);
    let total = format_bytes(space.total_bytes);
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

/// Checks whether `state_dir` is a real, writable directory without following symlinks.
fn probe_state_dir(state_dir: &Path) -> StateDirProbe {
    match fs::symlink_metadata(state_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return StateDirProbe::Symlink;
            }
            if !meta.file_type().is_dir() {
                return StateDirProbe::NotDir;
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Err(create_err) = fs::create_dir_all(state_dir) {
                return StateDirProbe::Unwritable(create_err.to_string());
            }
            match fs::symlink_metadata(state_dir) {
                Ok(meta) if meta.file_type().is_symlink() => return StateDirProbe::Symlink,
                Ok(meta) if !meta.file_type().is_dir() => return StateDirProbe::NotDir,
                Ok(_) => {}
                Err(meta_err) => return StateDirProbe::Unwritable(meta_err.to_string()),
            }
        }
        Err(e) => return StateDirProbe::Unwritable(e.to_string()),
    }

    let probe = state_dir.join(format!(".doctor-write-probe-{}", std::process::id()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            StateDirProbe::Writable
        }
        Err(e) => StateDirProbe::Unwritable(e.to_string()),
    }
}

fn print_human(view: &DoctorView, lang: Lang, source: LangSource) {
    let lang_name = text(lang, &format!("lang.{}", lang.code()));
    let source_name = text(lang, &source.label_key());
    println!("{}", text(lang, "doctor.title"));
    println!(
        "{}",
        format(lang, "doctor.version", &[("version", &view.version)])
    );
    println!("{}", format(lang, "doctor.os", &[("os", view.os.as_str())]));
    println!(
        "{}",
        format(
            lang,
            "doctor.lang",
            &[("lang", &lang_name), ("source", &source_name)]
        )
    );
    println!(
        "{}",
        format(lang, "doctor.state_dir", &[("path", &view.state_dir)])
    );
    println!(
        "{}",
        format(lang, "doctor.config_dir", &[("path", &view.config_dir)])
    );
    println!("{}", text(lang, "doctor.checks_heading"));
    for check in &view.checks {
        let status = text(lang, &check.status.label_key());
        println!(
            "{}",
            format(
                lang,
                "doctor.check_line",
                &[
                    ("status", &status),
                    ("code", check.code.code()),
                    ("message", &check.message),
                ]
            )
        );
        if let Some(ref remediation) = check.remediation {
            println!(
                "{}",
                format(
                    lang,
                    "doctor.check_remediation",
                    &[("remediation", remediation)]
                )
            );
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;
    let b = bytes as f64;
    if b >= TIB {
        format!("{:.1} TiB", b / TIB)
    } else if b >= GIB {
        format!("{:.1} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
        let (checks, code) = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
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
        let (checks, code) = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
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
        let (checks, code) = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
        assert_eq!(code, ExitCode::Error);
        let state = checks
            .iter()
            .find(|c| c.code == DoctorCheckCode::StateDirWritable)
            .unwrap();
        assert_eq!(state.status, DoctorCheckStatus::Fail);
        assert!(state.remediation.is_some());
    }

    #[test]
    fn probe_state_dir_handles_real_dir_and_regular_file() {
        let base = std::env::temp_dir().join(format!(
            "kitx9-sweep-doctor-state-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let dir = base.join("state");
        assert_eq!(probe_state_dir(&dir), StateDirProbe::Writable);

        let file = base.join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        assert_eq!(probe_state_dir(&file), StateDirProbe::NotDir);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn symlink_state_dir_fails_with_remediation() {
        let mut probes = ok_probes();
        probes.state_dir_check = StateDirProbe::Symlink;
        let (checks, code) = evaluate_checks(&probes, Path::new("/tmp/state"), Lang::En);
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
        let (checks, code) = evaluate_checks(&probes, &PathBuf::from("/tmp/state"), Lang::En);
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
