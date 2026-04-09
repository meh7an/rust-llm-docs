use anyhow::{Context, Result, bail};
use cargo_metadata::{Metadata, MetadataCommand, Package};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct DiscoveredProject {
    pub root_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub workspace: bool,
    pub packages: Vec<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct BuildArtifacts {
    pub raw_dir: PathBuf,
    pub files: Vec<PathBuf>,
}

pub fn discover_project(root_dir: &Path) -> Result<DiscoveredProject> {
    if !root_dir.exists() {
        bail!("directory does not exist: {}", root_dir.display());
    }

    if !root_dir.is_dir() {
        bail!("path is not a directory: {}", root_dir.display());
    }

    let manifest_path = root_dir.join("Cargo.toml");
    if !manifest_path.exists() {
        bail!("Cargo.toml not found in {}", root_dir.display());
    }

    let metadata = load_metadata(&manifest_path)?;
    let workspace_members: HashSet<_> = metadata.workspace_members.iter().cloned().collect();

    let mut packages: Vec<String> = metadata
        .packages
        .iter()
        .filter(|pkg| workspace_members.contains(&pkg.id))
        .map(package_name)
        .collect();

    packages.sort();
    packages.dedup();

    let workspace = packages.len() > 1 || is_virtual_manifest(&metadata, &manifest_path);

    Ok(DiscoveredProject {
        root_dir: root_dir.to_path_buf(),
        manifest_path,
        workspace,
        packages,
    })
}

pub fn build_rustdoc_json(
    manifest_path: &Path,
    packages: &[String],
    all_features: bool,
    output_dir: &Path,
) -> Result<BuildArtifacts> {
    if packages.is_empty() {
        bail!("no packages discovered for this project")
    }

    let raw_dir = output_dir.join("raw");
    let docs_dir = output_dir.join("target-doc");

    if raw_dir.exists() {
        fs::remove_dir_all(&raw_dir)
            .with_context(|| format!("failed to clear {}", raw_dir.display()))?;
    }
    fs::create_dir_all(&raw_dir)
        .with_context(|| format!("failed to create {}", raw_dir.display()))?;
    fs::create_dir_all(&docs_dir)
        .with_context(|| format!("failed to create {}", docs_dir.display()))?;

    let mut produced = Vec::new();

    for pkg in packages {
        run_rustdoc_for_package(manifest_path, pkg, all_features, &docs_dir)?;

        let doc_json = docs_dir
            .join("doc")
            .join(format!("{}.json", pkg.replace('-', "_")));
        if !doc_json.exists() {
            bail!(
                "rustdoc JSON was not produced for package '{}' at {}",
                pkg,
                doc_json.display()
            );
        }

        let target = raw_dir.join(format!("{}.json", pkg));
        fs::copy(&doc_json, &target).with_context(|| {
            format!(
                "failed to copy rustdoc JSON from {} to {}",
                doc_json.display(),
                target.display()
            )
        })?;
        produced.push(target);
    }

    Ok(BuildArtifacts {
        raw_dir,
        files: produced,
    })
}

fn run_rustdoc_for_package(
    manifest_path: &Path,
    package: &str,
    all_features: bool,
    target_dir: &Path,
) -> Result<()> {
    let mut cmd = Command::new("cargo");
    cmd.arg("+nightly")
        .arg("rustdoc")
        .arg("--manifest-path")
        .arg(manifest_path)
        .arg("-p")
        .arg(package)
        .arg("--lib")
        .arg("--target-dir")
        .arg(target_dir);

    if all_features {
        cmd.arg("--all-features");
    }

    cmd.arg("--")
        .arg("-Z")
        .arg("unstable-options")
        .arg("--output-format")
        .arg("json");

    let output = cmd
        .output()
        .with_context(|| format!("failed to run cargo rustdoc for package '{}'", package))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "cargo rustdoc failed for package '{}'.\nstdout:\n{}\nstderr:\n{}",
            package,
            stdout,
            stderr
        );
    }

    Ok(())
}

fn load_metadata(manifest_path: &Path) -> Result<Metadata> {
    MetadataCommand::new()
        .manifest_path(manifest_path)
        .exec()
        .with_context(|| {
            format!(
                "failed to run cargo metadata for {}",
                manifest_path.display()
            )
        })
}

fn package_name(pkg: &Package) -> String {
    pkg.name.to_string()
}

fn is_virtual_manifest(metadata: &Metadata, manifest_path: &Path) -> bool {
    let workspace_root = metadata.workspace_root.as_std_path();
    let manifest_parent = manifest_path.parent();

    match manifest_parent {
        Some(parent) => workspace_root == parent && metadata.root_package().is_none(),
        None => false,
    }
}
