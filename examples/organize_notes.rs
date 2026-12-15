//! Offline maintenance for an explicitly supplied library; never calls AI.
use anyhow::{Context, Result};
use course2md::{artifact, result_layout};
use std::path::PathBuf;

fn main() -> Result<()> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("Supply a library directory")?,
    );
    let prune = std::env::args().any(|arg| arg == "--prune");
    let arguments: Vec<_> = std::env::args_os().collect();
    let prompt = arguments
        .windows(2)
        .find(|pair| pair[0] == "--prompt-file")
        .map(|pair| std::fs::read_to_string(&pair[1]))
        .transpose()?;
    let aliases: serde_json::Value = std::fs::read(root.join(".course2md-titles.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut records = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let course = entry?.path();
        if !course.join("current.json").is_file() {
            continue;
        }
        let pointer: artifact::CurrentVersion =
            serde_json::from_slice(&std::fs::read(course.join("current.json"))?)?;
        let path = artifact::safe_asset_path(&course, &pointer.manifest)?;
        let version = path.parent().context("Invalid note version")?;
        let manifest = artifact::read_manifest(&path)?;
        artifact::validate_version(version, &manifest)?;
        let mut document: artifact::Document =
            serde_json::from_slice(&std::fs::read(version.join(&manifest.document))?)?;
        if let Some(name) = course.file_name().and_then(|name| name.to_str())
            && let Some(title) = aliases["names"][name].as_str()
        {
            document.meta.title = title.to_owned();
        }
        let mut removed = Vec::new();
        if !manifest.partial {
            result_layout::write_reading_entry_with_prompt(
                &course,
                version,
                &document,
                prompt.as_deref(),
            )?;
            if prune {
                removed = result_layout::prune_failed_versions(version, &[])?;
            }
        }
        records.push(serde_json::json!({"course":course,"version":version,"removed":removed}));
    }
    println!("{}", serde_json::to_string(&records)?);
    Ok(())
}
