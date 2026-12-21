use crate::config::{DEFAULT_TIMEOUT_SECS, ProjectConfig};
use crate::logger;
use gpui_kit::component::{Icon, IconName};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeOp {
    Added,
    Modified,
    Deleted,
}

impl ChangeOp {
    pub fn icon(&self) -> Icon {
        match self {
            ChangeOp::Added => Icon::new(IconName::Plus),
            ChangeOp::Modified => Icon::new(IconName::Asterisk),
            ChangeOp::Deleted => Icon::new(IconName::Minus),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChangeItem {
    pub op: ChangeOp,
    pub file: String,
    pub selected: bool,
    /// server -> has_change
    pub server_status: Vec<(String, bool)>,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub message: String,
}

pub type SharedLogs = Arc<Mutex<Vec<LogEntry>>>;

/// Why a run stopped early, if it did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunReport {
    pub cancelled: bool,
    pub timed_out: bool,
}

impl RunReport {
    pub fn is_completed(&self) -> bool {
        !self.cancelled && !self.timed_out
    }
}

pub fn run_dry_run(
    project: &ProjectConfig,
    servers: &[String],
    extra_args: &str,
    logs: &SharedLogs,
    timeout_secs: u64,
    cancel: &AtomicBool,
) -> (Vec<ChangeItem>, RunReport) {
    let mut all_items: Vec<ChangeItem> = Vec::new();
    let mut report = RunReport::default();

    log_info(logs, "Starting dry-run comparison...");

    for server in servers {
        if cancel.load(Ordering::SeqCst) {
            log_warn(logs, "Dry-run cancelled by user.");
            report.cancelled = true;
            break;
        }
        log_separator(logs, &format!("Server: {}", server));

        let cmd = build_dry_run_command(project, server, extra_args);

        log_command(logs, &cmd_to_string(&cmd));

        let stdout = match execute_command(cmd, timeout_secs, cancel) {
            CommandOutcome::Completed { stdout, stderr } => {
                if !stderr.is_empty() {
                    log_error(logs, &format!("rsync stderr: {}", stderr));
                }
                stdout
            }
            CommandOutcome::SpawnFailed(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
                continue;
            }
            CommandOutcome::Cancelled => {
                log_warn(logs, "Dry-run cancelled by user.");
                report.cancelled = true;
                break;
            }
            CommandOutcome::TimedOut {
                timeout_secs: limit,
            } => {
                log_error(
                    logs,
                    &format!("rsync timed out after {} seconds on {}.", limit, server),
                );
                report.timed_out = true;
                break;
            }
        };

        let mut new_lines = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("building file list")
                || trimmed.starts_with("sending incremental file list")
                || trimmed.starts_with("Transfer starting:")
                || trimmed.starts_with("sent ")
                || trimmed.starts_with("total size is")
                || (trimmed.starts_with("cd") && trimmed.ends_with("/"))
            {
                continue;
            }
            new_lines.push(trimmed.to_string());
        }

        if new_lines.is_empty() {
            log_info(logs, "No changes detected for this server.");
        } else {
            log_block(logs, &new_lines.join("\n"));
        }

        for line in &new_lines {
            let (op, file) = if line.starts_with("*deleting ") {
                (
                    ChangeOp::Deleted,
                    line.trim_start_matches("*deleting").trim().to_string(),
                )
            } else if line.starts_with("<f+") {
                (ChangeOp::Added, after("++ ", line))
            } else {
                (ChangeOp::Modified, after(".. ", line))
            };

            if let Some(existing) = all_items.iter_mut().find(|i| i.file == file) {
                existing.server_status.push((server.clone(), true));
            } else {
                all_items.push(ChangeItem {
                    op,
                    file,
                    selected: false,
                    server_status: vec![(server.clone(), true)],
                });
            }
        }
    }

    // Add servers that had no changes for each file
    for item in &mut all_items {
        for server in servers {
            if !item.server_status.iter().any(|(s, _)| s == server) {
                item.server_status.push((server.clone(), false));
            }
        }
    }

    // Sort: directories first, then by op, then by name
    all_items.sort_by(|a, b| {
        let a_is_dir = a.file.ends_with('/');
        let b_is_dir = b.file.ends_with('/');
        b_is_dir.cmp(&a_is_dir).then_with(|| a.file.cmp(&b.file))
    });

    if report.is_completed() {
        log_info(
            logs,
            &format!("Dry-run completed. {} changes found.", all_items.len()),
        );
    }

    (all_items, report)
}

pub fn run_sync(
    project: &ProjectConfig,
    items: &[ChangeItem],
    servers: &[String],
    extra_args: &str,
    logs: &SharedLogs,
    timeout_secs: u64,
    cancel: &AtomicBool,
) -> RunReport {
    let mut report = RunReport::default();
    log_info(logs, "Starting sync...");

    for server in servers {
        if cancel.load(Ordering::SeqCst) {
            log_warn(logs, "Sync cancelled by user.");
            report.cancelled = true;
            break;
        }
        log_separator(logs, &format!("Server: {}", server));

        let cmd = build_sync_command(project, items, server, extra_args);

        log_command(logs, &cmd_to_string(&cmd));

        match execute_command(cmd, timeout_secs, cancel) {
            CommandOutcome::Completed { stdout, stderr } => {
                if !stdout.is_empty() {
                    log_block(logs, &stdout);
                }
                if !stderr.is_empty() {
                    log_error(logs, &stderr);
                }
            }
            CommandOutcome::SpawnFailed(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
            }
            CommandOutcome::Cancelled => {
                log_warn(logs, "Sync cancelled by user.");
                report.cancelled = true;
                break;
            }
            CommandOutcome::TimedOut {
                timeout_secs: limit,
            } => {
                log_error(
                    logs,
                    &format!("rsync timed out after {} seconds on {}.", limit, server),
                );
                report.timed_out = true;
                break;
            }
        }
    }

    if report.is_completed() {
        log_separator(logs, "Sync completed");
    } else if report.cancelled {
        log_separator(logs, "Sync cancelled");
    } else {
        log_separator(logs, "Sync timed out");
    }
    report
}

pub fn run_sync_all(
    project: &ProjectConfig,
    servers: &[String],
    extra_args: &str,
    logs: &SharedLogs,
    timeout_secs: u64,
    cancel: &AtomicBool,
) -> RunReport {
    let mut report = RunReport::default();
    log_info(logs, "Starting full sync...");

    for server in servers {
        if cancel.load(Ordering::SeqCst) {
            log_warn(logs, "Full sync cancelled by user.");
            report.cancelled = true;
            break;
        }
        log_separator(logs, &format!("Server: {}", server));

        let cmd = build_sync_all_command(project, server, extra_args);

        log_command(logs, &cmd_to_string(&cmd));

        match execute_command(cmd, timeout_secs, cancel) {
            CommandOutcome::Completed { stdout, stderr } => {
                if !stdout.is_empty() {
                    log_block(logs, &stdout);
                }
                if !stderr.is_empty() {
                    log_error(logs, &stderr);
                }
            }
            CommandOutcome::SpawnFailed(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
            }
            CommandOutcome::Cancelled => {
                log_warn(logs, "Full sync cancelled by user.");
                report.cancelled = true;
                break;
            }
            CommandOutcome::TimedOut {
                timeout_secs: limit,
            } => {
                log_error(
                    logs,
                    &format!("rsync timed out after {} seconds on {}.", limit, server),
                );
                report.timed_out = true;
                break;
            }
        }
    }

    if report.is_completed() {
        log_separator(logs, "Full sync completed");
    } else if report.cancelled {
        log_separator(logs, "Full sync cancelled");
    } else {
        log_separator(logs, "Full sync timed out");
    }
    report
}

pub fn run_diff(
    file: &str,
    op: ChangeOp,
    project: &ProjectConfig,
    server: &str,
    logs: &SharedLogs,
) -> String {
    log_info(logs, &format!("Diffing {} against {}...", file, server));

    match op {
        ChangeOp::Added => {
            let local_path = format!("{}/{}", project.local, file);
            if is_binary_local(&local_path) {
                log_info(logs, &format!("{} is a binary file — cannot diff", file));
                return "Binary file — cannot diff".to_string();
            }
            let content = match std::fs::read(&local_path) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                Err(e) => {
                    log_error(logs, &format!("Failed to read local file: {}", e));
                    return format!("Error: {}", e);
                }
            };
            let diff = single_side_diff(file, &content, true);
            log_block(logs, &diff);
            diff
        }
        ChangeOp::Deleted => {
            if is_binary_remote(file, project, server) {
                log_info(logs, &format!("Remote {} is binary — cannot diff", file));
                return "Binary file — cannot diff".to_string();
            }
            let cmd_str = format!("ssh {} 'cat \"{}/{}\"'", server, project.remote, file);
            log_command(logs, &cmd_str);
            match Command::new("bash").arg("-c").arg(&cmd_str).output() {
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    if !stderr.is_empty() {
                        log_error(logs, &format!("ssh stderr: {}", stderr));
                    }
                    if !output.status.success() && output.stdout.is_empty() {
                        return format!("Error: {}", stderr.trim());
                    }
                    let content = String::from_utf8_lossy(&output.stdout).to_string();
                    let diff = single_side_diff(file, &content, false);
                    log_block(logs, &diff);
                    diff
                }
                Err(e) => {
                    log_error(logs, &format!("Failed to read remote file: {}", e));
                    format!("Error: {}", e)
                }
            }
        }
        ChangeOp::Modified => {
            let local_path = format!("{}/{}", project.local, file);
            if is_binary_local(&local_path) {
                log_info(logs, &format!("{} is a binary file — cannot diff", file));
                return "Binary file — cannot diff".to_string();
            }
            if is_binary_remote(file, project, server) {
                log_info(logs, &format!("Remote {} is binary — cannot diff", file));
                return "Binary file — cannot diff".to_string();
            }

            let cmd_str = format!(
                "ssh {} 'cat \"{}/{}\"' | diff -u -L \"a/{}\" -L \"b/{}\" - \"{}/{}\"",
                server, project.remote, file, file, file, project.local, file
            );

            log_command(logs, &cmd_str);

            let output = Command::new("bash").arg("-c").arg(&cmd_str).output();

            match output {
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    if !stderr.is_empty() {
                        log_error(logs, &format!("diff stderr: {}", stderr));
                    }
                    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                    if stdout.is_empty() {
                        log_info(logs, "No differences.");
                        String::from("No differences.")
                    } else {
                        log_block(logs, &stdout);
                        stdout
                    }
                }
                Err(e) => {
                    log_error(logs, &format!("Failed to execute diff: {}", e));
                    format!("Error: {}", e)
                }
            }
        }
    }
}

/// Build a unified diff for a file that only exists on one side:
/// added files show every line as `+`, deleted files show every line as `-`.
fn single_side_diff(file: &str, content: &str, added: bool) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let count = lines.len();
    let mut out = String::new();
    if added {
        out.push_str("--- /dev/null\n");
        out.push_str(&format!("+++ b/{}\n", file));
        if count == 0 {
            out.push_str("@@ -0,0 +0,0 @@\n");
        } else {
            out.push_str(&format!("@@ -0,0 +1,{} @@\n", count));
            for line in &lines {
                out.push('+');
                out.push_str(line);
                out.push('\n');
            }
        }
    } else {
        out.push_str(&format!("--- a/{}\n", file));
        out.push_str("+++ /dev/null\n");
        if count == 0 {
            out.push_str("@@ -0,0 +0,0 @@\n");
        } else {
            out.push_str(&format!("@@ -1,{} +0,0 @@\n", count));
            for line in &lines {
                out.push('-');
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

// --- Log helpers ---

fn log_info(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::info(msg);
}

fn log_command(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::command(msg);
}

fn log_error(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::error(msg);
}

fn log_block(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::info(msg);
}

fn log_separator(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::info(msg);
}

fn log_warn(logs: &SharedLogs, msg: &str) {
    push_log(logs, msg);
    logger::warn(msg);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopReason {
    Cancelled,
    TimedOut,
}

#[derive(Debug)]
enum CommandOutcome {
    Completed { stdout: String, stderr: String },
    Cancelled,
    TimedOut { timeout_secs: u64 },
    SpawnFailed(String),
}

/// Run a child process while draining its pipes and watching for a timeout or
/// a user cancellation. On Unix the child is placed in its own process group
/// so rsync's ssh children are terminated together with rsync.
fn execute_command(mut cmd: Command, timeout_secs: u64, cancel: &AtomicBool) -> CommandOutcome {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => return CommandOutcome::SpawnFailed(err.to_string()),
    };
    let mut stdout_pipe = child.stdout.take().expect("piped stdout");
    let mut stderr_pipe = child.stderr.take().expect("piped stderr");
    let stdout_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let stderr_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let timeout_secs = if timeout_secs == 0 {
        DEFAULT_TIMEOUT_SECS
    } else {
        timeout_secs
    };
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut stop = None;
    let mut wait_error = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            stop = Some(StopReason::Cancelled);
            stop_child(&mut child);
            break;
        }
        if Instant::now() >= deadline {
            stop = Some(StopReason::TimedOut);
            stop_child(&mut child);
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(err) => {
                wait_error = Some(err.to_string());
                stop_child(&mut child);
                break;
            }
        }
    }

    let stdout = String::from_utf8_lossy(&stdout_handle.join().unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&stderr_handle.join().unwrap_or_default()).to_string();
    if let Some(err) = wait_error {
        return CommandOutcome::SpawnFailed(err);
    }
    match stop {
        Some(StopReason::Cancelled) => CommandOutcome::Cancelled,
        Some(StopReason::TimedOut) => CommandOutcome::TimedOut { timeout_secs },
        None => CommandOutcome::Completed { stdout, stderr },
    }
}

fn stop_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let pgid = child.id() as i32;
        if pgid > 0 {
            // SAFETY: kill(2) with a negative pid targets the child's own
            // process group, which was created with process_group(0).
            unsafe {
                libc::kill(-pgid, libc::SIGTERM);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => {}
                Err(_) => break,
            }
            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        if pgid > 0 {
            // SAFETY: same process group as above; force-kill if rsync ignored
            // SIGTERM.
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn push_log(logs: &SharedLogs, msg: &str) {
    if let Ok(mut lg) = logs.lock() {
        let now = chrono::Local::now().format("%H:%M:%S").to_string();
        lg.push(LogEntry {
            timestamp: now,
            message: msg.to_string(),
        });
    }
}

// --- Helpers ---

/// Append the whitespace-separated extra args shared by dry-run and sync.
fn append_extra_args(cmd: &mut Command, extra_args: &str) {
    for arg in extra_args.split_whitespace() {
        if !arg.is_empty() {
            cmd.arg(arg);
        }
    }
}

fn append_exclude_file(cmd: &mut Command, project: &ProjectConfig) {
    if let Some(exclude_file) = local_exclude_file(project) {
        cmd.arg(format!("--exclude-from={}", exclude_file));
    }
}

fn append_ignore_patterns(cmd: &mut Command, project: &ProjectConfig) {
    for pattern in project.rsync.ignore_patterns() {
        cmd.arg(format!("--exclude={}", pattern));
    }
}

fn build_dry_run_command(project: &ProjectConfig, server: &str, extra_args: &str) -> Command {
    let mut cmd = Command::new("rsync");
    cmd.arg("-Ccrvnzi");
    append_extra_args(&mut cmd, extra_args);
    append_exclude_file(&mut cmd, project);
    append_ignore_patterns(&mut cmd, project);
    // -C (--cvs-exclude) hides "core" by default; keep it included unless an
    // explicit ignore pattern above asked for it to be excluded.
    cmd.arg("--include=core");
    cmd.arg(format!("{}/", project.local));
    cmd.arg(format!("{}:{}", server, project.remote));
    cmd
}

fn build_sync_all_command(project: &ProjectConfig, server: &str, extra_args: &str) -> Command {
    let mut cmd = Command::new("rsync");
    cmd.arg("-crvz");
    append_extra_args(&mut cmd, extra_args);
    append_exclude_file(&mut cmd, project);
    append_ignore_patterns(&mut cmd, project);
    cmd.arg(format!("{}/", project.local));
    cmd.arg(format!("{}:{}", server, project.remote));
    cmd
}

fn sync_include_patterns(items: &[ChangeItem]) -> Vec<String> {
    let mut include_patterns: Vec<String> = items
        .iter()
        .flat_map(|item| {
            let mut v = Vec::new();
            let parts: Vec<&str> = item.file.split('/').collect();
            if parts.len() > 1 {
                let mut prefix = String::new();
                for dir in &parts[..parts.len() - 1] {
                    if !prefix.is_empty() {
                        prefix.push('/');
                    }
                    prefix.push_str(dir);
                    v.push(format!("--include=/{}/", prefix));
                }
            }
            if item.file.ends_with('/') {
                v.push(format!("--include=/{}/", item.file.trim_end_matches('/')));
            } else {
                v.push(format!("--include=/{}", item.file));
            }
            v
        })
        .collect();
    include_patterns.sort_by(|a, b| {
        let a_is_dir = a.ends_with('/');
        let b_is_dir = b.ends_with('/');
        b_is_dir.cmp(&a_is_dir).then(a.cmp(b))
    });
    include_patterns.dedup();
    include_patterns
}

fn build_sync_command(
    project: &ProjectConfig,
    items: &[ChangeItem],
    server: &str,
    extra_args: &str,
) -> Command {
    let include_patterns = sync_include_patterns(items);
    let mut cmd = Command::new("rsync");
    cmd.arg("-crvz");
    append_extra_args(&mut cmd, extra_args);
    append_exclude_file(&mut cmd, project);
    append_ignore_patterns(&mut cmd, project);
    for pattern in &include_patterns {
        cmd.arg(pattern);
    }
    cmd.arg("--exclude=*");
    cmd.arg(format!("{}/", project.local));
    cmd.arg(format!("{}:{}", server, project.remote));
    cmd
}

/// Command line shown in the UI for Compare (dry-run).
pub fn preview_dry_run_command(project: &ProjectConfig, server: &str, extra_args: &str) -> String {
    cmd_to_string(&build_dry_run_command(project, server, extra_args))
}

/// Command line shown in the UI for Sync Selected.
pub fn preview_sync_selected_command(
    project: &ProjectConfig,
    items: &[ChangeItem],
    server: &str,
    extra_args: &str,
) -> String {
    cmd_to_string(&build_sync_command(project, items, server, extra_args))
}

/// Command line shown in the UI for Sync All.
pub fn preview_sync_all_command(project: &ProjectConfig, server: &str, extra_args: &str) -> String {
    cmd_to_string(&build_sync_all_command(project, server, extra_args))
}

/// Use `<local>/exclude-list.txt` when the project author provides one.
fn local_exclude_file(project: &ProjectConfig) -> Option<String> {
    let path = format!("{}/exclude-list.txt", project.local.trim_end_matches('/'));
    if Path::new(&path).is_file() {
        Some(path)
    } else {
        None
    }
}

fn after(search: &str, subject: &str) -> String {
    subject
        .find(search)
        .map(|pos| subject[pos + search.len()..].to_string())
        .unwrap_or_default()
}

fn cmd_to_string(cmd: &Command) -> String {
    std::iter::once(cmd.get_program().to_string_lossy().into_owned())
        .chain(cmd.get_args().map(|a| a.to_string_lossy().into_owned()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check if a local file is binary by reading the first 8KB and looking for null bytes.
fn is_binary_local(path: &str) -> bool {
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut buf = [0u8; 8192];
    let n = file.read(&mut buf).unwrap_or(0);
    buf[..n].contains(&0)
}

/// Check if a remote file is binary via `ssh … file -b --mime`.
/// On ssh/file failure returns false so the real error surfaces in `run_diff`.
fn is_binary_remote(file: &str, project: &ProjectConfig, server: &str) -> bool {
    let cmd_str = format!(
        "ssh {} 'file -b --mime \"{}/{}\"'",
        server, project.remote, file
    );
    let output = Command::new("bash").arg("-c").arg(&cmd_str).output();
    match output {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mime = stdout.trim();
            // If the mime type doesn't start with "text/", it's binary
            !mime.is_empty() && !mime.starts_with("text/")
        }
        _ => false,
    }
}
#[cfg(test)]
mod diff_tests {
    use super::*;
    use gpui_kit::component::diff::DiffFile;

    #[test]
    fn added_and_deleted_single_side_diffs_parse() {
        let added = single_side_diff("src/new.rs", "fn main() {}\nprintln!();\n", true);
        assert!(added.starts_with("--- /dev/null\n+++ b/src/new.rs\n"));
        let files = DiffFile::parse(&added).expect("added diff parses");
        assert_eq!(files.len(), 1);

        let deleted = single_side_diff("old.txt", "one\ntwo\n", false);
        assert!(deleted.starts_with("--- a/old.txt\n+++ /dev/null\n"));
        let files = DiffFile::parse(&deleted).expect("deleted diff parses");
        assert_eq!(files.len(), 1);

        let empty_added = single_side_diff("empty.txt", "", true);
        assert!(DiffFile::parse(&empty_added).is_ok());
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    #[test]
    fn command_captures_stdout_and_stderr() {
        let outcome = execute_command(
            shell("echo hello; echo err >&2"),
            5,
            &AtomicBool::new(false),
        );
        match outcome {
            CommandOutcome::Completed { stdout, stderr } => {
                assert_eq!(stdout.trim(), "hello");
                assert_eq!(stderr.trim(), "err");
            }
            other => panic!("expected Completed, got {:?}", other),
        }
    }

    #[test]
    fn command_times_out() {
        let start = Instant::now();
        let outcome = execute_command(shell("sleep 5"), 1, &AtomicBool::new(false));
        assert!(matches!(
            outcome,
            CommandOutcome::TimedOut { timeout_secs: 1 }
        ));
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn command_can_be_cancelled_while_running() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            flag.store(true, Ordering::SeqCst);
        });
        let start = Instant::now();
        let outcome = execute_command(shell("sleep 5"), 30, cancel.as_ref());
        assert!(matches!(outcome, CommandOutcome::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
