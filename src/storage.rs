use anyhow::{Context, Result};
use directories::ProjectDirs;
use std::fs;
use std::path::PathBuf;

use crate::model::ProjectRegistry;

const APP_QUALIFIER: &str = "com";
const APP_ORG: &str = "local";
const APP_NAME: &str = "rust-llm-docs";

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from(APP_QUALIFIER, APP_ORG, APP_NAME)
        .context("could not determine application directories")
}

pub fn config_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.config_dir().to_path_buf())
}

pub fn data_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.data_local_dir().to_path_buf())
}

pub fn registry_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("projects.json"))
}

pub fn ensure_dirs() -> Result<()> {
    fs::create_dir_all(config_dir()?)?;
    fs::create_dir_all(data_dir()?)?;
    Ok(())
}

pub fn load_registry() -> Result<ProjectRegistry> {
    ensure_dirs()?;
    let path = registry_path()?;
    if !path.exists() {
        return Ok(ProjectRegistry::default());
    }

    let content = fs::read_to_string(&path)
        .with_context(|| format!("failed to read registry file: {}", path.display()))?;

    let registry = serde_json::from_str::<ProjectRegistry>(&content)
        .with_context(|| format!("failed to parse registry file: {}", path.display()))?;

    Ok(registry)
}

pub fn save_registry(registry: &ProjectRegistry) -> Result<()> {
    ensure_dirs()?;
    let path = registry_path()?;
    let json = serde_json::to_string_pretty(registry)?;
    fs::write(&path, json)
        .with_context(|| format!("failed to write registry file: {}", path.display()))?;
    Ok(())
}
