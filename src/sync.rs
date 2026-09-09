use crate::config::ProjectConfig;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use gpui_kit::component::{Icon, IconName};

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
    pub level: LogLevel,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Command,
    Error,
    Block,
    Separator,
}

pub type SharedLogs = Arc<Mutex<Vec<LogEntry>>>;

pub fn run_dry_run(
    project: &ProjectConfig,
    servers: &[String],
    logs: &SharedLogs,
) -> Vec<ChangeItem> {
    let local = &project.local;
    let remote = &project.remote;
    let mut all_items: Vec<ChangeItem> = Vec::new();

    log_info(logs, "Starting dry-run comparison...");

    for server in servers {
        log_separator(logs, &format!("Server: {}", server));

        let mut cmd = Command::new("rsync");
        cmd.arg("-Ccrnvzi");
        cmd.arg("--delete");
        if let Some(ref exclude_file) = project.exclude_file {
            cmd.arg(format!("--exclude-from={}", exclude_file));
        }
        cmd.arg(format!("{}/", local));
        cmd.arg(format!("{}:{}", server, remote));

        log_command(logs, &cmd_to_string(&cmd));

        let stdout = match cmd.output() {
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !stderr.is_empty() {
                    log_error(logs, &format!("rsync stderr: {}", stderr));
                }
                String::from_utf8_lossy(&output.stdout).to_string()
            }
            Err(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
                continue;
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
                    selected: true,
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
        b_is_dir
            .cmp(&a_is_dir)
            .then_with(|| a.file.cmp(&b.file))
    });

    log_info(
        logs,
        &format!("Dry-run completed. {} changes found.", all_items.len()),
    );

    all_items
}

pub fn run_sync(
    project: &ProjectConfig,
    items: &[ChangeItem],
    servers: &[String],
    logs: &SharedLogs,
) {
    log_info(logs, "Starting sync...");

    for server in servers {
        log_separator(logs, &format!("Server: {}", server));

        let mut include_patterns: Vec<String> = items
            .iter()
            .flat_map(|item| {
                let mut v = Vec::new();
                if item.file.contains('/') {
                    if let Some(parent) = Path::new(&item.file).parent().and_then(|p| p.to_str()) {
                        v.push(format!("--include={}/", parent));
                    }
                }
                v.push(format!("--include=/{}/", item.file));
                v
            })
            .collect();
        include_patterns.sort_by(|a, b| {
            let a_is_dir = a.ends_with('/');
            let b_is_dir = b.ends_with('/');
            b_is_dir.cmp(&a_is_dir).then(a.cmp(b))
        });
        include_patterns.dedup();

        let mut cmd = Command::new("rsync");
        cmd.arg("-crvz");
        cmd.arg("--delete");
        for pattern in &include_patterns {
            cmd.arg(pattern);
        }
        cmd.arg("--exclude=*");
        cmd.arg(format!("{}/", project.local));
        cmd.arg(format!("{}:{}", server, project.remote));

        log_command(logs, &cmd_to_string(&cmd));

        match cmd.output() {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !stdout.is_empty() {
                    log_block(logs, &stdout);
                }
                if !stderr.is_empty() {
                    log_error(logs, &stderr);
                }
            }
            Err(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
            }
        }
    }

    log_separator(logs, "Sync completed");
}

pub fn run_sync_all(project: &ProjectConfig, servers: &[String], logs: &SharedLogs) {
    log_info(logs, "Starting full sync...");

    for server in servers {
        log_separator(logs, &format!("Server: {}", server));

        let mut cmd = Command::new("rsync");
        cmd.arg("-crvz");
        cmd.arg("--delete");
        if let Some(ref exclude_file) = project.exclude_file {
            cmd.arg(format!("--exclude-from={}", exclude_file));
        }
        cmd.arg(format!("{}/", project.local));
        cmd.arg(format!("{}:{}", server, project.remote));

        log_command(logs, &cmd_to_string(&cmd));

        match cmd.output() {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !stdout.is_empty() {
                    log_block(logs, &stdout);
                }
                if !stderr.is_empty() {
                    log_error(logs, &stderr);
                }
            }
            Err(e) => {
                log_error(logs, &format!("Failed to execute rsync: {}", e));
            }
        }
    }

    log_separator(logs, "Full sync completed");
}

pub fn run_cat_local(file: &str, project: &ProjectConfig, logs: &SharedLogs) -> String {
    log_info(logs, &format!("Reading local file: {}", file));
    let local_path = format!("{}/{}", project.local, file);
    match std::fs::read_to_string(&local_path) {
        Ok(content) => {
            log_info(logs, &format!("Local file {} ({} bytes)", file, content.len()));
            content
        }
        Err(e) => {
            log_error(logs, &format!("Failed to read local file {}: {}", file, e));
            format!("Error reading local file: {}", e)
        }
    }
}

pub fn run_cat_remote(file: &str, project: &ProjectConfig, server: &str, logs: &SharedLogs) -> String {
    log_info(logs, &format!("Reading remote file: {} @ {}", file, server));
    let cmd_str = format!("ssh {} 'cat \"{}/{}\"'", server, project.remote, file);
    log_command(logs, &cmd_str);
    let output = Command::new("bash").arg("-c").arg(&cmd_str).output();
    match output {
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.is_empty() {
                log_error(logs, &format!("ssh stderr: {}", stderr));
            }
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            if stdout.is_empty() {
                log_info(logs, "Remote file is empty or does not exist.");
                String::from("(remote file is empty or does not exist)")
            } else {
                log_block(logs, &stdout);
                stdout
            }
        }
        Err(e) => {
            log_error(logs, &format!("Failed to read remote file: {}", e));
            format!("Error: {}", e)
        }
    }
}

pub fn run_diff(file: &str, project: &ProjectConfig, server: &str, logs: &SharedLogs) -> String {
    log_info(logs, &format!("Diffing {} against {}...", file, server));

    let cmd_str = format!(
        "ssh {} 'cat \"{}/{}\"' | diff - \"{}/{}\"",
        server, project.remote, file, project.local, file
    );

    log_command(logs, &cmd_str);

    let output = Command::new("bash")
        .arg("-c")
        .arg(&cmd_str)
        .output();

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

// --- Log helpers ---

fn log_info(logs: &SharedLogs, msg: &str) {
    push_log(logs, LogLevel::Info, msg);
}

fn log_command(logs: &SharedLogs, msg: &str) {
    push_log(logs, LogLevel::Command, msg);
}

fn log_error(logs: &SharedLogs, msg: &str) {
    push_log(logs, LogLevel::Error, msg);
}

fn log_block(logs: &SharedLogs, msg: &str) {
    push_log(logs, LogLevel::Block, msg);
}

fn log_separator(logs: &SharedLogs, msg: &str) {
    push_log(logs, LogLevel::Separator, msg);
}

fn push_log(logs: &SharedLogs, level: LogLevel, msg: &str) {
    if let Ok(mut lg) = logs.lock() {
        let now = chrono::Local::now().format("%H:%M:%S").to_string();
        lg.push(LogEntry {
            timestamp: now,
            level,
            message: msg.to_string(),
        });
    }
}

// --- Helpers ---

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