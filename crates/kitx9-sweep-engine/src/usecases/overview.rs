//! `overview`: the numbers behind the desktop Home page, read-only.
//!
//! Every value comes from a stored record or a port; nothing is estimated
//! here. A value the engine cannot know is absent, not zero.

use kitx9_sweep_core::i18n::LangSource;
use kitx9_sweep_core::output::{
    DoctorCheckCode, DoctorCheckStatus, LatestScanView, OverviewView, PermissionSummary,
    VolumeUsageView,
};
use kitx9_sweep_core::{Lang, Totals, schema_tag};

use crate::usecases::plan::PlanStatus;
use crate::{Engine, EngineError};

/// How many recent runs the overview lists.
pub const OVERVIEW_RUNS: usize = 3;

impl Engine {
    pub fn overview(&self) -> Result<OverviewView, EngineError> {
        let home_volume = self.home_volume_space().ok().map(|space| VolumeUsageView {
            total_bytes: space.total_bytes,
            free_bytes: space.free_bytes,
        });

        let latest_scan = self.latest_scan()?.map(|record| LatestScanView {
            created_at: record.created_at,
            totals: Totals::of(&record.items),
        });

        let plans_waiting_for_approval = self
            .list_plans()?
            .iter()
            .filter(|p| matches!(p.status, PlanStatus::Pending))
            .count() as u64;

        let listing = self.list_runs_report()?;
        let pending_trash_bytes = listing.runs.iter().map(|r| r.pending_trash).sum();
        let runs_skipped = listing.skipped.len() as u64;
        let recent_runs = listing.runs.into_iter().take(OVERVIEW_RUNS).collect();

        // The language only renders messages; the summary reads statuses.
        let doctor = self.doctor(Lang::En, LangSource::Default);

        Ok(OverviewView {
            schema: schema_tag("overview"),
            home_volume,
            latest_scan,
            plans_waiting_for_approval,
            pending_trash_bytes,
            runs_skipped,
            recent_runs,
            permission: permission_of(&doctor.checks),
        })
    }
}

fn permission_of(checks: &[kitx9_sweep_core::output::DoctorCheckView]) -> PermissionSummary {
    let status_of = |code| checks.iter().find(|c| c.code == code).map(|c| c.status);
    let fda = status_of(DoctorCheckCode::FullDiskAccess);
    let state = status_of(DoctorCheckCode::StateDirWritable);
    if fda == Some(DoctorCheckStatus::Fail) || state == Some(DoctorCheckStatus::Fail) {
        PermissionSummary::Missing
    } else if fda == Some(DoctorCheckStatus::Warn) {
        PermissionSummary::Unknown
    } else {
        PermissionSummary::Ok
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::{
        Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Plan, PlanAction, PlanItem, Risk,
        RuleId, Run, RunEntry, RunId, RunOutcome, ScanRecord, Timestamp,
    };
    use std::path::Path;

    use super::*;
    use crate::ports::{Clock, FullDiskAccessStatus, StateDirProbe, StateStore, Trash};
    use crate::testing::FakeWorld;

    fn item(path: &str, bytes: u64, estimate: bool) -> Item {
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("python.pip-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: bytes,
                bytes_reclaimable: bytes,
                estimate,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        }
    }

    fn plan_at(created: Timestamp, path: &str) -> Plan {
        Plan::new(
            Os::Linux,
            created,
            vec![PlanItem {
                item: item(path, 10, false),
                action: PlanAction::Trash,
            }],
        )
    }

    #[test]
    fn empty_state_has_no_scan_no_runs_and_zero_counts() {
        let w = FakeWorld::new();
        let o = w.engine.overview().unwrap();
        assert_eq!(o.schema, "kitx9-sweep/overview@1");
        assert!(o.latest_scan.is_none());
        assert_eq!(o.plans_waiting_for_approval, 0);
        assert_eq!(o.pending_trash_bytes, 0);
        assert!(o.recent_runs.is_empty());
        assert_eq!(o.permission, PermissionSummary::Ok);
        assert_eq!(
            o.home_volume,
            Some(VolumeUsageView {
                total_bytes: 100 * 1024 * 1024 * 1024,
                free_bytes: 10 * 1024 * 1024 * 1024,
            })
        );
    }

    #[test]
    fn volume_numbers_follow_the_port() {
        let w = FakeWorld::new();
        w.fs.set_total_bytes(500);
        w.fs.set_free_bytes(120);
        let v = w.engine.overview().unwrap().home_volume.unwrap();
        assert_eq!((v.total_bytes, v.free_bytes), (500, 120));
    }

    #[test]
    fn latest_scan_reports_time_total_and_count() {
        let w = FakeWorld::new();
        let at = w.clock.now();
        w.state
            .save_scan(&ScanRecord::new(
                at,
                vec![item("/a", 100, false), item("/b", 50, true)],
            ))
            .unwrap();
        let scan = w.engine.overview().unwrap().latest_scan.unwrap();
        assert_eq!(scan.created_at, at);
        assert_eq!(scan.totals.items, 2);
        assert_eq!(scan.totals.bytes.bytes_reclaimable, 150);
        assert!(scan.totals.bytes.estimate);
    }

    #[test]
    fn counts_only_plans_waiting_for_approval() {
        let w = FakeWorld::new();
        let now = w.clock.now();
        let waiting = plan_at(now, "/a");
        let approved = plan_at(now.plus_ms(1), "/b");
        let expired = plan_at(Timestamp::from_unix_ms(0), "/c");
        for p in [&waiting, &approved, &expired] {
            w.state.save_plan(p).unwrap();
        }
        w.state
            .save_approval(&Approval::new(
                approved.plan_hash.clone(),
                ApprovedBy::Tty,
                now,
                approved.expires_at,
            ))
            .unwrap();
        assert_eq!(w.engine.overview().unwrap().plans_waiting_for_approval, 1);
    }

    #[test]
    fn pending_trash_sums_runs_and_lists_the_three_newest() {
        let w = FakeWorld::new();
        let t0 = w.clock.now();
        for (i, bytes) in [1000u64, 2000, 3000, 4000].into_iter().enumerate() {
            let path = format!("/home/u/.cache/f{i}");
            w.fs.add_file(&path, bytes);
            let ticket = w
                .trash
                .move_to_trash(Path::new(&path), t0.plus_ms(i as i64), bytes)
                .unwrap();
            let mut run = Run::new(
                RunId(format!("run-{i}")),
                plan_at(t0, &path).plan_hash,
                t0.plus_ms(i as i64),
            );
            run.entries.push(RunEntry {
                item_id: ItemId::from_path(&path),
                path,
                outcome: RunOutcome::Trashed { ticket },
            });
            w.state.save_run(&run).unwrap();
        }
        let o = w.engine.overview().unwrap();
        assert_eq!(o.pending_trash_bytes, 10_000);
        let ids: Vec<_> = o.recent_runs.iter().map(|r| r.id.0.as_str()).collect();
        assert_eq!(ids, ["run-3", "run-2", "run-1"]);
        assert_eq!(o.runs_skipped, 0);
    }

    #[test]
    fn unreadable_runs_are_counted_not_hidden() {
        let w = FakeWorld::new();
        w.state.add_unreadable_run("run-bad");
        assert_eq!(w.engine.overview().unwrap().runs_skipped, 1);
    }

    #[test]
    fn permission_summary_follows_doctor() {
        let w = FakeWorld::macos();
        w.host
            .set_full_disk_access(Some(FullDiskAccessStatus::Granted));
        assert_eq!(
            w.engine.overview().unwrap().permission,
            PermissionSummary::Ok
        );
        w.host
            .set_full_disk_access(Some(FullDiskAccessStatus::Denied));
        assert_eq!(
            w.engine.overview().unwrap().permission,
            PermissionSummary::Missing
        );
        w.host
            .set_full_disk_access(Some(FullDiskAccessStatus::Unknown));
        assert_eq!(
            w.engine.overview().unwrap().permission,
            PermissionSummary::Unknown
        );
        w.host.set_full_disk_access(None);
        w.host.set_state_dir(StateDirProbe::Symlink);
        assert_eq!(
            w.engine.overview().unwrap().permission,
            PermissionSummary::Missing
        );
    }
}

#[cfg(test)]
mod doctor_use_case_tests {
    use kitx9_sweep_core::i18n::LangSource;
    use kitx9_sweep_core::output::DoctorCheckCode;
    use kitx9_sweep_core::{ExitCode, Lang};

    use crate::ports::FullDiskAccessStatus;
    use crate::testing::FakeWorld;

    #[test]
    fn doctor_builds_the_view_and_exit_code_from_the_ports() {
        let w = FakeWorld::macos();
        w.host
            .set_full_disk_access(Some(FullDiskAccessStatus::Denied));
        let view = w.engine.doctor(Lang::En, LangSource::Default);
        assert_eq!(view.schema, "kitx9-sweep/doctor@2");
        assert_eq!(view.state_dir, w.engine.state_dir().display().to_string());
        assert!(
            view.checks
                .iter()
                .any(|c| c.code == DoctorCheckCode::HomeVolumeSpace)
        );
        assert_eq!(view.exit_code(), ExitCode::NoPermission);
    }
}
