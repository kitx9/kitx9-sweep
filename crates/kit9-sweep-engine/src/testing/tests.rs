//! Tests of the fakes themselves, so later use-case tests can rely on them.

use std::path::Path;

use kit9_sweep_core::{ApprovedBy, Os, Plan, RunId};

use super::*;
use crate::EngineError;
use crate::ports::*;

#[test]
fn fake_fs_never_follows_links() {
    let w = FakeWorld::new();
    w.fs.add_file("/home/u/.cache/go-build/aa/file", 5000);
    w.fs.add_link("/home/u/.cache/go-build/link");
    let meta =
        w.fs.symlink_metadata(Path::new("/home/u/.cache/go-build/link"))
            .unwrap();
    assert_eq!(meta.kind, EntryKind::Link);
    assert!(matches!(
        w.fs.read_dir(Path::new("/home/u/.cache/go-build/link")),
        Err(PortError::IsLink(_))
    ));
    let entries = w.fs.read_dir(Path::new("/home/u/.cache/go-build")).unwrap();
    assert_eq!(entries.len(), 2);
    let file =
        w.fs.symlink_metadata(Path::new("/home/u/.cache/go-build/aa/file"))
            .unwrap();
    assert_eq!(file.allocated, 8192);
}

#[test]
fn fake_fs_hardlinks_share_identity() {
    let fs = FakeFileSystem::new();
    fs.add_file("/store/pkg", 100);
    fs.add_hardlink("/proj/node_modules/pkg", "/store/pkg");
    let a = fs.symlink_metadata(Path::new("/store/pkg")).unwrap();
    let b = fs
        .symlink_metadata(Path::new("/proj/node_modules/pkg"))
        .unwrap();
    assert_eq!((a.identity.inode, a.identity.nlink), (b.identity.inode, 2));
    assert_eq!(a.identity.nlink, 2);
}

#[test]
fn fake_trash_moves_restores_and_purges() {
    let w = FakeWorld::new();
    w.fs.add_file("/home/u/.cache/go-build/x", 10);
    let path = Path::new("/home/u/.cache/go-build");
    let t = w.trash.move_to_trash(path, w.clock.now(), 4096).unwrap();
    assert!(!w.fs.exists(path));
    w.trash.restore(&t).unwrap();
    assert!(w.fs.exists("/home/u/.cache/go-build/x"));
    let t = w.trash.move_to_trash(path, w.clock.now(), 4096).unwrap();
    assert_eq!(w.trash.purge(&t).unwrap(), 4096);
    assert!(w.trash.tickets().is_empty());
    assert_eq!(w.trash.purged().len(), 1);
}

#[test]
fn other_fakes_behave() {
    let w = FakeWorld::new();
    w.process.hold("/tmp/claude-501/sock", 42, "claude");
    assert_eq!(
        w.process
            .holders(Path::new("/tmp/claude-501"))
            .unwrap()
            .len(),
        1
    );
    assert!(
        w.process
            .holders(Path::new("/tmp/other"))
            .unwrap()
            .is_empty()
    );

    w.audit.set_failing(true);
    let rec = kit9_sweep_core::audit::AuditRecord {
        at: w.clock.now(),
        event: kit9_sweep_core::audit::AuditEvent::RunFinished {
            run_id: RunId("r1".into()),
        },
    };
    assert!(w.audit.append(&rec).is_err());
    w.audit.set_failing(false);
    w.audit.append(&rec).unwrap();
    assert_eq!(w.audit.records().len(), 1);

    let before = w.clock.now();
    w.clock.advance_hours(2);
    assert_eq!(w.clock.now(), before.plus_hours(2));

    w.tools
        .respond("go", &["env", "GOCACHE"], 0, "/home/u/.cache/go-build\n");
    let out = w
        .tools
        .run(&ToolInvocation {
            program: "go".into(),
            args: vec!["env".into(), "GOCACHE".into()],
            timeout_ms: 1000,
        })
        .unwrap();
    assert_eq!(out.stdout.trim(), "/home/u/.cache/go-build");
    assert!(
        w.tools
            .run(&ToolInvocation {
                program: "pnpm".into(),
                args: vec![],
                timeout_ms: 1
            })
            .is_err()
    );

    let plan = Plan::new(Os::Linux, w.clock.now(), vec![]);
    w.state.save_plan(&plan).unwrap();
    assert_eq!(w.state.load_plan(&plan.plan_hash).unwrap(), plan);
    let approver = FakeApprover::approving(ApprovedBy::Tui);
    match approver.request(&plan, w.clock.now()).unwrap() {
        ApprovalDecision::Approved(a) => assert!(a.covers(&plan.plan_hash, w.clock.now())),
        ApprovalDecision::Denied => panic!("expected approval"),
    }
    assert_eq!(
        FakeApprover::denying()
            .request(&plan, w.clock.now())
            .unwrap(),
        ApprovalDecision::Denied
    );

    let spec = ScheduleSpec {
        program: "kit9-sweep".into(),
        args: vec!["policy".into(), "run".into()],
        interval_hours: 24,
    };
    w.scheduler.install(&spec).unwrap();
    assert_eq!(
        w.scheduler.status().unwrap(),
        ScheduleStatus::Installed(spec)
    );
}

#[test]
fn use_case_stubs_report_not_implemented() {
    let w = FakeWorld::new();
    let e = &w.engine;
    assert_eq!(e.os(), Os::Linux);
    assert!(matches!(
        e.scan(&Default::default()),
        Err(EngineError::NotImplemented("scan"))
    ));
    assert!(matches!(
        e.plan(&[], &Default::default()),
        Err(EngineError::NotImplemented("plan"))
    ));
    assert!(matches!(
        e.purge(&Default::default()),
        Err(EngineError::NotImplemented("purge"))
    ));
    assert!(matches!(
        e.undo(&RunId("r".into())),
        Err(EngineError::NotImplemented("undo"))
    ));
}
