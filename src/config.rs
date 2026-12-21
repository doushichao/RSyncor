use crate::logger;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const CONFIG_DIR: &str = ".config/rsyncor";
const CONFIG_FILE: &str = "config.yaml";
const DEV_CONFIG_FILE: &str = "config.dev.yaml";
pub const DEFAULT_TIMEOUT_SECS: u64 = 120;

fn default_timeout_secs() -> u64 {
    DEFAULT_TIMEOUT_SECS
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub projects: Vec<ProjectConfig>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RsyncOptions {
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub bwlimit: Option<u32>,
    #[serde(default)]
    pub extra_args: String,
    /// Ignore patterns, one per line in the UI, passed as `--exclude=<pattern>`.
    #[serde(default)]
    pub ignore_files: Vec<String>,
    /// Abort a running rsync process after this many seconds.
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

impl Default for RsyncOptions {
    fn default() -> Self {
        Self {
            delete: false,
            bwlimit: None,
            extra_args: String::new(),
            ignore_files: Vec::new(),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

impl RsyncOptions {
    pub fn args(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.delete {
            parts.push("--delete".to_string());
        }
        if let Some(limit) = self.bwlimit
            && limit > 0
        {
            parts.push(format!("--bwlimit={}", limit));
        }
        let extra = self.extra_args.trim();
        if !extra.is_empty() {
            parts.push(extra.to_string());
        }
        parts.join(" ")
    }

    /// Args plus the ignore patterns, for the Options panel preview only.
    pub fn effective_args(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let base = self.args();
        if !base.is_empty() {
            parts.push(base);
        }
        for pattern in self.ignore_patterns() {
            parts.push(format!("--exclude={}", pattern));
        }
        parts.join(" ")
    }

    pub fn ignore_patterns(&self) -> Vec<String> {
        self.ignore_files
            .iter()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect()
    }

    pub fn active_count(&self) -> usize {
        let mut count = 0;
        if self.delete {
            count += 1;
        }
        if self.bwlimit.filter(|limit| *limit > 0).is_some() {
            count += 1;
        }
        if !self.extra_args.trim().is_empty() {
            count += 1;
        }
        if !self.ignore_patterns().is_empty() {
            count += 1;
        }
        if self.timeout_secs != DEFAULT_TIMEOUT_SECS {
            count += 1;
        }
        count
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProjectConfig {
    pub name: String,
    pub local: String,
    pub remote: String,
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub rsync: RsyncOptions,
}

fn config_path_for(home: &Path, dev: bool) -> PathBuf {
    home.join(CONFIG_DIR)
        .join(if dev { DEV_CONFIG_FILE } else { CONFIG_FILE })
}

/// Installed/bundled builds use `config.yaml`; `cargo run`/`cargo build`
/// binaries (under `target/{debug,release}`) use a separate `config.dev.yaml`
/// so development never touches the installed app's projects.
fn is_dev_build() -> bool {
    if env::var("RSYNCOR_DEV")
        .map(|value| matches!(value.trim(), "1" | "true" | "yes"))
        .unwrap_or(false)
    {
        return true;
    }
    let Ok(exe) = env::current_exe() else {
        return cfg!(debug_assertions);
    };
    let path = exe.to_string_lossy();
    if path.contains(".app/Contents/MacOS/") {
        return false;
    }
    let mut components = exe.components();
    while let Some(component) = components.next() {
        if component.as_os_str() == "target"
            && components
                .as_path()
                .components()
                .next()
                .is_some_and(|next| matches!(next.as_os_str().to_str(), Some("debug" | "release")))
        {
            return true;
        }
    }
    cfg!(debug_assertions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_and_dev_config_paths_are_separate() {
        let home = PathBuf::from("/home/tester");
        let installed = config_path_for(&home, false);
        let dev = config_path_for(&home, true);
        assert_eq!(installed, home.join(".config/rsyncor/config.yaml"));
        assert_eq!(dev, home.join(".config/rsyncor/config.dev.yaml"));
        assert_ne!(installed, dev);
    }

    #[test]
    fn projects_json_round_trip_and_shapes() {
        let projects = vec![ProjectConfig {
            name: "demo".to_string(),
            local: "/local/demo".to_string(),
            remote: "/remote/demo".to_string(),
            servers: vec!["u@host1".to_string(), "u@host2".to_string()],
            rsync: RsyncOptions {
                delete: true,
                bwlimit: Some(500),
                extra_args: "--partial".to_string(),
                ignore_files: vec!["*.log".to_string(), "node_modules/".to_string()],
                timeout_secs: 120,
            },
        }];
        let json = AppConfig::export_projects_json(&projects);
        assert!(!json.contains("rsync"));
        assert!(json.contains("\"servers\""));
        let parsed = AppConfig::projects_from_json(&json).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "demo");
        assert_eq!(parsed[0].servers, vec!["u@host1", "u@host2"]);
        assert_eq!(parsed[0].rsync, RsyncOptions::default());

        let wrapped = format!("{{\"projects\": {}}}", json);
        assert_eq!(AppConfig::projects_from_json(&wrapped).unwrap().len(), 1);

        let single = r#"{"name":"solo","local":"/l","remote":"/r"}"#;
        let parsed = AppConfig::projects_from_json(single).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "solo");
        assert!(parsed[0].servers.is_empty());

        assert!(AppConfig::projects_from_json("[]").is_err());
        assert!(AppConfig::projects_from_json("not json").is_err());
        assert!(AppConfig::projects_from_json(r#"[{"local":"/l","remote":"/r"}]"#).is_err());
    }

    #[test]
    fn rsync_options_timeout_defaults_to_120() {
        assert_eq!(RsyncOptions::default().timeout_secs, 120);
        let old_yaml: RsyncOptions = serde_yaml::from_str("delete: false\n").unwrap();
        assert_eq!(old_yaml.timeout_secs, 120);
        let explicit: RsyncOptions = serde_yaml::from_str("timeout_secs: 45\n").unwrap();
        assert_eq!(explicit.timeout_secs, 45);
        assert_eq!(explicit.active_count(), 1);
    }
}

impl AppConfig {
    /// Export projects as pretty JSON without the per-project rsync options.
    pub fn export_projects_json(projects: &[ProjectConfig]) -> String {
        #[derive(Serialize)]
        struct ExportProject<'a> {
            name: &'a str,
            local: &'a str,
            remote: &'a str,
            servers: &'a [String],
        }
        let exported: Vec<ExportProject<'_>> = projects
            .iter()
            .map(|project| ExportProject {
                name: &project.name,
                local: &project.local,
                remote: &project.remote,
                servers: &project.servers,
            })
            .collect();
        serde_json::to_string_pretty(&exported).unwrap_or_else(|_| "[]".to_string())
    }

    /// Parse a JSON export: an array of projects, a `{ "projects": [...] }` object,
    /// or a single project object. Fields are trimmed; servers may be omitted.
    pub fn projects_from_json(text: &str) -> Result<Vec<ProjectConfig>, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("JSON is empty".to_string());
        }
        let value: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|err| format!("Invalid JSON: {}", err))?;
        let projects: Vec<ProjectConfig> = match &value {
            serde_json::Value::Array(_) => serde_json::from_value(value)
                .map_err(|err| format!("Invalid project JSON: {}", err))?,
            serde_json::Value::Object(map) if map.contains_key("projects") => {
                serde_json::from_value::<AppConfig>(value)
                    .map_err(|err| format!("Invalid config JSON: {}", err))?
                    .projects
            }
            serde_json::Value::Object(_) => vec![
                serde_json::from_value::<ProjectConfig>(value)
                    .map_err(|err| format!("Invalid project JSON: {}", err))?,
            ],
            _ => {
                return Err(
                    "JSON must be an array of projects or an object with a \"projects\" array"
                        .to_string(),
                );
            }
        };
        if projects.is_empty() {
            return Err("No projects found in JSON".to_string());
        }
        let mut cleaned = Vec::with_capacity(projects.len());
        for (index, mut project) in projects.into_iter().enumerate() {
            project.name = project.name.trim().to_string();
            project.local = project.local.trim().to_string();
            project.remote = project.remote.trim().to_string();
            project.servers = project
                .servers
                .into_iter()
                .map(|server| server.trim().to_string())
                .filter(|server| !server.is_empty())
                .collect();
            if project.name.is_empty() || project.local.is_empty() || project.remote.is_empty() {
                return Err(format!(
                    "Project #{} is missing name, local directory or remote directory",
                    index + 1
                ));
            }
            cleaned.push(project);
        }
        Ok(cleaned)
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if !path.exists() {
            let default = Self::default();
            default.save();
            return default;
        }
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) => {
                logger::error(&format!(
                    "Failed to read config {}: {}",
                    path.display(),
                    err
                ));
                serde_yaml::to_string(&Self::default()).unwrap_or_default()
            }
        };
        match serde_yaml::from_str(&content) {
            Ok(config) => config,
            Err(err) => {
                logger::error(&format!(
                    "Failed to parse config {}: {}",
                    path.display(),
                    err
                ));
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent()
            && let Err(err) = fs::create_dir_all(parent)
        {
            logger::error(&format!(
                "Failed to create config directory {}: {}",
                parent.display(),
                err
            ));
            return;
        }
        let yaml = match serde_yaml::to_string(self) {
            Ok(yaml) => yaml,
            Err(err) => {
                logger::error(&format!("Failed to serialize config: {}", err));
                return;
            }
        };
        if let Err(err) = fs::write(&path, yaml) {
            logger::error(&format!(
                "Failed to write config {}: {}",
                path.display(),
                err
            ));
        }
    }

    pub fn config_path() -> PathBuf {
        if let Ok(override_path) = env::var("RSYNCOR_CONFIG") {
            let trimmed = override_path.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        config_path_for(&PathBuf::from(home), is_dev_build())
    }

    pub fn add_project(&mut self, project: ProjectConfig) {
        self.projects.push(project);
        self.save();
    }

    pub fn update_project(&mut self, index: usize, project: ProjectConfig) {
        if index < self.projects.len() {
            self.projects[index] = project;
            self.save();
        }
    }

    pub fn remove_project(&mut self, index: usize) {
        if index < self.projects.len() {
            self.projects.remove(index);
            self.save();
        }
    }
}
