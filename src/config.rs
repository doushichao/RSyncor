use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

const CONFIG_DIR: &str = ".config/rsyncor";
const CONFIG_FILE: &str = "config.yaml";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub projects: Vec<ProjectConfig>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProjectConfig {
    pub name: String,
    pub local: String,
    pub remote: String,
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default)]
    pub exclude_file: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self { projects: vec![] }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = Self::config_path();
        if !path.exists() {
            let default = Self::default();
            default.save();
            return default;
        }
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|_| serde_yaml::to_string(&Self::default()).unwrap());
        serde_yaml::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).ok();
        }
        let yaml = serde_yaml::to_string(self).unwrap_or_default();
        fs::write(&path, yaml).ok();
    }

    fn config_path() -> PathBuf {
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(CONFIG_DIR).join(CONFIG_FILE)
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