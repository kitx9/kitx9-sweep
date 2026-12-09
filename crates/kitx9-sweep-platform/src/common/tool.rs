//! Runs external tools (`docker system df`, `pnpm store prune`, ...)
//! directly, never through a shell, with a timeout and capped output.

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kitx9_sweep_engine::ports::{PortError, PortResult, ToolInvocation, ToolOutput, ToolRunner};

/// Bytes kept per stream (stdout, stderr); the rest is read and dropped.
const DEFAULT_MAX_OUTPUT_BYTES: usize = 1024 * 1024;
/// How often the child is polled for exit.
const POLL: Duration = Duration::from_millis(10);
/// How long output may keep arriving after the child exits (a process it
/// started can hold the pipes open).
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// Runs tools with `std::process::Command` (never a shell), with a timeout.
///
/// The program is looked up on `PATH` plus the OS's well-known install
/// directories (a GUI app often starts with a short `PATH`). A missing
/// program is [`PortError::NotFound`]; a timeout kills the child and the
/// processes it started and is [`PortError::Io`].
#[derive(Debug, Clone)]
pub struct ProcessToolRunner {
    /// Directories searched in order; `None` means [`default_search_dirs`]
    /// at run time.
    search_dirs: Option<Vec<PathBuf>>,
    max_output_bytes: usize,
}

impl Default for ProcessToolRunner {
    fn default() -> Self {
        Self {
            search_dirs: None,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
        }
    }
}

impl ProcessToolRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Searches only `dirs` (in order) instead of the default directories.
    pub fn with_search_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.search_dirs = Some(dirs);
        self
    }

    /// Keeps at most `bytes` of stdout and of stderr.
    pub fn with_max_output_bytes(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes;
        self
    }

    fn dirs(&self) -> Vec<PathBuf> {
        self.search_dirs.clone().unwrap_or_else(default_search_dirs)
    }
}

impl ToolRunner for ProcessToolRunner {
    fn run(&self, invocation: &ToolInvocation) -> PortResult<ToolOutput> {
        let program = &invocation.program;
        let dirs = self.dirs();
        let path =
            find_program(program, &dirs).ok_or_else(|| PortError::NotFound(program.clone()))?;

        let mut cmd = Command::new(&path);
        cmd.args(&invocation.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Scripts the tool runs (`#!/usr/bin/env node`, helper binaries)
        // resolve against the same directories. Explicit search dirs leave
        // the inherited `PATH` alone.
        if self.search_dirs.is_none()
            && let Ok(joined) = std::env::join_paths(&dirs)
        {
            cmd.env("PATH", joined);
        }
        tree::prepare(&mut cmd);

        let started = Instant::now();
        let mut child = cmd.spawn().map_err(|e| spawn_error(program, &path, &e))?;
        let tree = tree::Tree::attach(&child);
        let captures = Capture::start(child.stdout.take(), self.max_output_bytes).and_then(|out| {
            Capture::start(child.stderr.take(), self.max_output_bytes).map(|err| (out, err))
        });
        let (stdout, stderr) = match captures {
            Ok(c) => c,
            Err(e) => {
                tree.kill(&mut child);
                let _ = child.wait();
                return Err(PortError::Io(format!("{program}: {e}")));
            }
        };

        let timeout = Duration::from_millis(invocation.timeout_ms);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => {
                    tree.kill(&mut child);
                    let _ = child.wait();
                    return Err(PortError::Io(format!("{program}: {e}")));
                }
            }
            let elapsed = started.elapsed();
            if elapsed >= timeout {
                tree.kill(&mut child);
                let _ = child.wait();
                return Err(PortError::Io(format!(
                    "{program} timed out after {} ms",
                    invocation.timeout_ms
                )));
            }
            thread::sleep(POLL.min(timeout - elapsed));
        };

        let drain_until = Instant::now() + DRAIN_GRACE;
        Ok(ToolOutput {
            exit_status: exit_code(status),
            stdout: stdout.finish(drain_until),
            stderr: stderr.finish(drain_until),
        })
    }
}

/// `PATH`, then the OS's well-known install directories. Relative entries
/// are dropped (they would resolve against the working directory), and so
/// are repeats.
pub fn default_search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(crate::native::paths::tool_dirs());
    absolute_unique(dirs)
}

fn absolute_unique(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::with_capacity(dirs.len());
    for dir in dirs {
        if dir.is_absolute() && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

/// The runnable file for `program`: a bare name is looked up in `dirs` (on
/// Windows with the `PATHEXT` extensions a process can be started from); a
/// name with a path separator is used only when absolute.
pub fn find_program(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if program.trim().is_empty() {
        return None;
    }
    if program.contains('/') || (cfg!(windows) && program.contains('\\')) {
        let path = Path::new(program);
        return (path.is_absolute() && is_runnable(path)).then(|| path.to_owned());
    }
    dirs.iter()
        .flat_map(|dir| candidates(dir, program))
        .find(|p| is_runnable(p))
}

#[cfg(windows)]
fn candidates(dir: &Path, program: &str) -> Vec<PathBuf> {
    let exts = launchable_exts();
    let lower = program.to_ascii_lowercase();
    if exts.iter().any(|e| lower.ends_with(e.as_str())) {
        return vec![dir.join(program)];
    }
    exts.iter()
        .map(|e| dir.join(format!("{program}{e}")))
        .collect()
}

#[cfg(not(windows))]
fn candidates(dir: &Path, program: &str) -> Vec<PathBuf> {
    vec![dir.join(program)]
}

/// `PATHEXT` in order, limited to what `CreateProcess` (and the standard
/// library's batch-file handling) can start: `.com`, `.exe`, `.bat`, `.cmd`.
#[cfg(windows)]
fn launchable_exts() -> Vec<String> {
    const LAUNCHABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];
    let from_env: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_default()
        .split(';')
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| LAUNCHABLE.contains(&e.as_str()))
        .collect();
    if from_env.is_empty() {
        LAUNCHABLE.iter().map(|e| (*e).to_owned()).collect()
    } else {
        from_env
    }
}

#[cfg(unix)]
fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    // Follows symlinks: package managers link binaries into `bin`.
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_runnable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

fn spawn_error(program: &str, path: &Path, e: &std::io::Error) -> PortError {
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(program.to_owned()),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(path.display().to_string()),
        _ => PortError::Io(format!("{program}: {e}")),
    }
}

/// The exit code; on Unix a signal death is `128 + signal`, like a shell.
fn exit_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    -1
}

/// One output stream read on its own thread, keeping the first `cap` bytes
/// and draining the rest so the child never blocks on a full pipe.
struct Capture {
    buf: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
}

impl Capture {
    fn start<R: Read + Send + 'static>(source: Option<R>, cap: usize) -> std::io::Result<Self> {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let reader = match source {
            Some(mut source) => {
                let buf = Arc::clone(&buf);
                Some(
                    thread::Builder::new()
                        .name("kitx9-tool-output".to_owned())
                        .spawn(move || {
                            let mut chunk = [0u8; 8192];
                            loop {
                                match source.read(&mut chunk) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        let mut b =
                                            buf.lock().unwrap_or_else(PoisonError::into_inner);
                                        let room = cap.saturating_sub(b.len());
                                        b.extend_from_slice(&chunk[..n.min(room)]);
                                    }
                                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                                    Err(_) => break,
                                }
                            }
                        })?,
                )
            }
            None => None,
        };
        Ok(Self { buf, reader })
    }

    /// The captured text (lossy UTF-8). Waits for the stream to close until
    /// `until`, then returns what arrived; a reader still blocked is left
    /// to end when the pipe closes.
    fn finish(self, until: Instant) -> String {
        if let Some(reader) = self.reader {
            while !reader.is_finished() && Instant::now() < until {
                thread::sleep(POLL);
            }
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
        let b = self.buf.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&b).into_owned()
    }
}

/// Kills the child together with the processes it started, so a timed-out
/// tool cannot leave work running (or hold the output pipes open).
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod tree {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    /// The child leads a new process group.
    pub fn prepare(cmd: &mut Command) {
        cmd.process_group(0);
    }

    #[derive(Debug)]
    pub struct Tree;

    impl Tree {
        pub fn attach(_child: &Child) -> Self {
            Self
        }

        pub fn kill(&self, child: &mut Child) {
            if let Ok(pid) = i32::try_from(child.id()) {
                // SAFETY: plain syscall with no pointers. The child leads its
                // own group (`process_group(0)`) and has not been reaped, so
                // the group id still belongs to it.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
            let _ = child.kill();
        }
    }
}

#[cfg(windows)]
mod tree {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr::null;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    /// No console window flashes up when the desktop app runs a tool.
    pub fn prepare(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    /// A job object holding the child and everything it starts. Closing it
    /// does not kill anything; only [`Tree::kill`] does.
    #[derive(Debug)]
    pub struct Tree(HANDLE);

    impl Tree {
        pub fn attach(child: &Child) -> Self {
            // SAFETY: null attributes and name create an anonymous job.
            let job = unsafe { CreateJobObjectW(null(), null()) };
            if job.is_null() {
                return Self(job);
            }
            // SAFETY: `job` was just created; the child handle is owned by
            // `child`, which outlives this call.
            let assigned = unsafe { AssignProcessToJobObject(job, child.as_raw_handle()) };
            if assigned == 0 {
                // SAFETY: `job` is a valid handle owned here and not used again.
                unsafe {
                    CloseHandle(job);
                }
                return Self(std::ptr::null_mut());
            }
            Self(job)
        }

        pub fn kill(&self, child: &mut Child) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is a valid job handle owned by this guard.
                unsafe {
                    TerminateJobObject(self.0, 1);
                }
            }
            let _ = child.kill();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is a valid job handle owned exclusively by this guard.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kitx9-tool-test-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes a fake tool called `name` into `dir`: a `/bin/sh` script on
    /// Unix, a `.cmd` batch file on Windows.
    fn write_tool(dir: &Path, name: &str, body: &str) -> PathBuf {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }
        #[cfg(windows)]
        {
            let path = dir.join(format!("{name}.cmd"));
            let body = body.replace('\n', "\r\n");
            std::fs::write(&path, format!("@echo off\r\n{body}\r\n")).unwrap();
            path
        }
    }

    fn invocation(program: &str, args: &[&str], timeout_ms: u64) -> ToolInvocation {
        ToolInvocation {
            program: program.to_owned(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            timeout_ms,
        }
    }

    #[cfg(unix)]
    const ECHO_TOOL: &str = "echo \"out:$1 $2\"\necho err >&2\nexit 3";
    #[cfg(windows)]
    const ECHO_TOOL: &str = "echo out:%1 %2\necho err 1>&2\nexit /b 3";

    #[test]
    fn runs_tool_found_in_search_dirs() {
        let dir = temp_dir("echo");
        write_tool(&dir, "fake-tool", ECHO_TOOL);
        let runner = ProcessToolRunner::new().with_search_dirs(vec![dir.clone()]);
        let out = runner
            .run(&invocation("fake-tool", &["system", "df"], 10_000))
            .unwrap();
        assert_eq!(out.exit_status, 3);
        assert_eq!(out.stdout.trim(), "out:system df");
        assert_eq!(out.stderr.trim(), "err");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn args_are_not_interpreted_by_a_shell() {
        let dir = temp_dir("noshell");
        write_tool(&dir, "fake-tool", ECHO_TOOL);
        let runner = ProcessToolRunner::new().with_search_dirs(vec![dir.clone()]);
        let tricky = if cfg!(windows) {
            "a&echo injected"
        } else {
            "a; echo injected"
        };
        let out = runner
            .run(&invocation("fake-tool", &[tricky], 10_000))
            .unwrap();
        assert!(out.stdout.contains("injected"), "{}", out.stdout);
        assert!(
            !out.stdout.lines().any(|l| l.trim() == "injected"),
            "{}",
            out.stdout
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_program_is_not_found() {
        let dir = temp_dir("missing");
        let runner = ProcessToolRunner::new().with_search_dirs(vec![dir.clone()]);
        let err = runner
            .run(&invocation("kitx9-no-such-tool", &[], 1_000))
            .unwrap_err();
        assert_eq!(err, PortError::NotFound("kitx9-no-such-tool".to_owned()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn timeout_kills_the_tool_and_what_it_started() {
        let dir = temp_dir("timeout");
        let marker = dir.join("finished");
        // Sleeps in a child process, then leaves a marker if still alive.
        #[cfg(unix)]
        let body = format!("sleep 2\ntouch '{}'", marker.display());
        #[cfg(windows)]
        let body = format!(
            "ping -n 3 127.0.0.1 >nul\necho done> \"{}\"",
            marker.display()
        );
        write_tool(&dir, "slow-tool", &body);
        let runner = ProcessToolRunner::new().with_search_dirs(vec![dir.clone()]);

        let started = Instant::now();
        let err = runner.run(&invocation("slow-tool", &[], 300)).unwrap_err();
        assert!(
            matches!(&err, PortError::Io(m) if m.contains("timed out")),
            "{err:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );

        thread::sleep(Duration::from_secs(4));
        assert!(!marker.exists(), "the tool kept running after the timeout");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn output_is_capped() {
        let dir = temp_dir("cap");
        write_tool(&dir, "loud-tool", "echo 0123456789abcdef");
        let runner = ProcessToolRunner::new()
            .with_search_dirs(vec![dir.clone()])
            .with_max_output_bytes(8);
        let out = runner.run(&invocation("loud-tool", &[], 10_000)).unwrap();
        assert_eq!(out.stdout, "01234567");
        assert_eq!(out.exit_status, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn find_program_searches_dirs_in_order() {
        let first = temp_dir("order-a");
        let second = temp_dir("order-b");
        let expected = write_tool(&second, "tool", "exit 0");
        // A directory with the tool's name is not runnable.
        #[cfg(unix)]
        std::fs::create_dir(first.join("tool")).unwrap();
        #[cfg(windows)]
        std::fs::create_dir(first.join("tool.cmd")).unwrap();

        let dirs = vec![first.clone(), second.clone()];
        assert_eq!(find_program("tool", &dirs), Some(expected.clone()));
        assert_eq!(
            find_program(expected.to_str().unwrap(), &[]),
            Some(expected.clone())
        );
        assert_eq!(find_program("", &dirs), None);
        assert_eq!(find_program("missing", &dirs), None);
        // A relative path is never resolved against the working directory.
        assert_eq!(find_program("./tool", &dirs), None);
        let _ = std::fs::remove_dir_all(first);
        let _ = std::fs::remove_dir_all(second);
    }

    #[cfg(windows)]
    #[test]
    fn find_program_accepts_an_explicit_extension() {
        let dir = temp_dir("ext");
        let expected = write_tool(&dir, "tool", "exit 0");
        let dirs = vec![dir.clone()];
        assert_eq!(find_program("tool.cmd", &dirs), Some(expected.clone()));
        assert_eq!(find_program("TOOL", &dirs), Some(dir.join("TOOL.cmd")));
        // Extensions outside PATHEXT's launchable set are never picked.
        std::fs::write(dir.join("other.ps1"), "").unwrap();
        assert_eq!(find_program("other", &dirs), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn find_program_skips_files_that_are_not_executable() {
        let dir = temp_dir("noexec");
        std::fs::write(dir.join("tool"), "#!/bin/sh\n").unwrap();
        assert_eq!(find_program("tool", std::slice::from_ref(&dir)), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_dirs_drop_relative_and_repeated_entries() {
        let abs = std::env::temp_dir();
        let dirs = absolute_unique(vec![
            PathBuf::from("relative/bin"),
            abs.clone(),
            abs.clone(),
        ]);
        assert_eq!(dirs, vec![abs]);
        assert!(default_search_dirs().iter().all(|d| d.is_absolute()));
    }
}
