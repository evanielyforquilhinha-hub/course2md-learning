//! Human-readable output locations; identities remain in manifests.

use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};

pub fn title_stem(title: &str) -> String {
    crate::config::sanitize_filename_with_fallback(title, "未命名课程")
        .chars()
        .take(48)
        .collect()
}

fn ordinary_directory(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_dir() && !meta.file_type().is_symlink()
}

pub fn find_course_directory(root: &Path, course_id: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !ordinary_directory(&path) {
            continue;
        }
        for name in ["current.json", ".course-id.json"] {
            if let Ok(bytes) = std::fs::read(path.join(name))
                && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && value["schema"] == 1
                && value["course_id"] == course_id
            {
                return Some(path);
            }
        }
    }
    None
}

/// Reserve a title without ever adopting an unrelated same-named directory.
pub fn course_directory(root: &Path, course_id: &str, title: &str) -> Result<PathBuf> {
    ensure!(
        crate::execution::valid_id(course_id),
        "Invalid course identity"
    );
    std::fs::create_dir_all(root.join(".course2md"))?;
    let _lock = crate::runtime::lock_file(&root.join(".course2md/result-names.lock"))?;
    if let Some(path) = find_course_directory(root, course_id) {
        return Ok(path);
    }
    let stem = format!("{}－课程资料", title_stem(title));
    for n in 1..10000 {
        let name = if n == 1 {
            stem.clone()
        } else {
            format!("{stem}（{n}）")
        };
        let path = root.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => {
                crate::checkpoint::atomic_write(
                    &path.join(".course-id.json"),
                    &serde_json::to_vec(&serde_json::json!({"schema":1,"course_id":course_id}))?,
                )?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    anyhow::bail!("Too many courses with the same name")
}

pub fn is_versions_directory(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n == "versions" || n == "版本记录")
}

pub fn course_results_root(version: &Path) -> PathBuf {
    version
        .parent()
        .filter(|p| is_versions_directory(p))
        .and_then(Path::parent)
        .unwrap_or(version)
        .to_path_buf()
}

pub fn versions_directory(course: &Path) -> PathBuf {
    let legacy = course.join("versions");
    if legacy.is_dir() {
        legacy
    } else {
        course.join("版本记录")
    }
}

pub fn find_version(course: &Path, id: &str) -> Option<PathBuf> {
    for name in ["版本记录", "versions"] {
        for entry in std::fs::read_dir(course.join(name))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            if !ordinary_directory(&path) {
                continue;
            }
            if let Ok(manifest) = crate::artifact::read_manifest(&path.join("manifest.json"))
                && manifest.version_id == id
            {
                return Some(path);
            }
        }
    }
    None
}

pub fn new_version_directory(course: &Path, revision: u64) -> PathBuf {
    let base = versions_directory(course);
    let stem = format!("第{revision:02}版－课堂笔记");
    let mut path = base.join(&stem);
    let mut n = 2;
    while path.exists() {
        path = base.join(format!("{stem}（{n}）"));
        n += 1;
    }
    path
}

/// Standalone entry: failures never replace the last readable successful export.
pub fn write_reading_entry(
    course: &Path,
    version: &Path,
    document: &crate::artifact::Document,
) -> Result<()> {
    write_reading_entry_with_prompt(course, version, document, None)
}

pub fn write_reading_entry_with_prompt(
    course: &Path,
    version: &Path,
    document: &crate::artifact::Document,
    prompt: Option<&str>,
) -> Result<()> {
    let entry = format!("{}－点击阅读.html", title_stem(&document.meta.title));
    let metadata = course.join(".reading-entry.json");
    let destination = course.join(&entry);
    let previous = std::fs::read(&metadata)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    if destination.exists() {
        let old: serde_json::Value = serde_json::from_slice(&std::fs::read(&metadata)?)?;
        ensure!(
            old["name"] == entry && old["sha256"] == crate::execution::file_digest(&destination)?,
            "Reading entry was edited; original file retained"
        );
    }
    let staging = tempfile::Builder::new()
        .prefix(".reading-")
        .tempdir_in(course)?;
    let html = staging.path().join("reading.html");
    crate::portable::write_document(version, document, crate::config::OutputFormat::Html, &html)?;
    let data = std::fs::read(html)?;
    crate::checkpoint::atomic_write(&destination, &data)?;
    crate::checkpoint::atomic_write(
        &metadata,
        &serde_json::to_vec(
            &serde_json::json!({"schema":1,"name":entry,"sha256":crate::execution::digest(&data)}),
        )?,
    )?;
    remove_previous_entry(course, previous.as_ref(), &entry)?;
    crate::ai_bundle::publish_entry_with_prompt(course, version, document, prompt)?;
    let guide = course.join("怎么使用这些资料.txt");
    if !guide.exists() {
        crate::checkpoint::atomic_write(&guide, "先打开“课程名－点击阅读.html”查看截图和课堂笔记。\n\nAI学习讲义：按教学提示词生成的详细讲解；开启并生成成功后才有。\n发给AI讲解：把“课程名－AI学习包.zip”上传到支持读取ZIP和图片的AI；不支持时解压后分批上传。\n版本记录：程序保留的原始证据和历史版本，一般无需打开。\n\n只有学习包不表示已经生成AI讲义；自动打包不调用AI，也不消耗模型额度。\n".as_bytes())?;
    }
    Ok(())
}

/// Rename only a single, unchanged file recorded as ours; keep user additions/edits.
pub(crate) fn remove_previous_entry(
    root: &Path,
    previous: Option<&serde_json::Value>,
    current: &str,
) -> Result<()> {
    if let Some(old) = previous
        && let Some(name) = old["name"].as_str()
        && name != current
        && Path::new(name).components().count() == 1
        && let Ok(path) = crate::artifact::safe_asset_path(root, name)
        && path.is_file()
        && old["sha256"] == crate::execution::file_digest(&path)?
    {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn include_extracted_exports(
    root: &Path,
    manifest: &crate::artifact::Manifest,
    allowed: &mut std::collections::BTreeSet<PathBuf>,
) -> Result<()> {
    use std::io::Read;
    const LIMIT: u64 = 16 * 1024 * 1024;
    for asset in &manifest.assets {
        if !asset.path.ends_with(".zip") {
            continue;
        }
        let mut archive = zip::ZipArchive::new(std::fs::File::open(root.join(&asset.path))?)?;
        for index in 0..archive.len() {
            let member = archive.by_index(index)?;
            if member.is_dir() || member.size() > LIMIT {
                continue;
            }
            let Some(relative) = member.enclosed_name() else {
                continue;
            };
            let derived = Path::new(&asset.path).with_extension("").join(relative);
            let Ok(full) = crate::artifact::safe_asset_path(root, &derived.to_string_lossy())
            else {
                continue;
            };
            if !std::fs::symlink_metadata(&full)?.file_type().is_file() {
                continue;
            }
            let mut data = Vec::new();
            member.take(LIMIT + 1).read_to_end(&mut data)?;
            if data.len() as u64 <= LIMIT
                && crate::execution::file_digest(&full)? == crate::execution::digest(&data)
            {
                allowed.insert(derived);
            }
        }
    }
    Ok(())
}

/// Delete only complete, owned failed-version trees; unknown user additions protect a tree.
pub fn prune_failed_versions(current: &Path, protected: &[PathBuf]) -> Result<Vec<PathBuf>> {
    use std::collections::BTreeSet;
    let manifest = crate::artifact::read_manifest(&current.join("manifest.json"))?;
    if manifest.partial {
        return Ok(Vec::new());
    }
    crate::artifact::validate_version(current, &manifest)?;
    let versions = current
        .parent()
        .filter(|p| is_versions_directory(p))
        .ok_or_else(|| anyhow::anyhow!("Invalid versions directory"))?;
    let course = versions
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Missing course directory"))?;
    let _lock = crate::runtime::lock_file(&course.join(".publish.lock"))?;
    let pointer: crate::artifact::CurrentVersion =
        serde_json::from_slice(&std::fs::read(course.join("current.json"))?)?;
    ensure!(
        pointer.version_id == manifest.version_id && pointer.course_id == manifest.course_id,
        "Replacement is not the current version"
    );
    let expected_current = crate::artifact::safe_asset_path(course, &pointer.manifest)?;
    ensure!(
        expected_current.canonicalize()?.parent() == Some(current.canonicalize()?.as_path()),
        "Current location mismatch"
    );
    let canonical = versions.canonicalize()?;
    let mut removed = Vec::new();
    for entry in std::fs::read_dir(versions)? {
        let path = entry?.path();
        if path == current || protected.iter().any(|p| p == &path) || !ordinary_directory(&path) {
            continue;
        }
        let Ok(old) = crate::artifact::read_manifest(&path.join("manifest.json")) else {
            continue;
        };
        if !old.partial
            || old.course_id != manifest.course_id
            || old.source_id != manifest.source_id
            || old.revision >= manifest.revision
        {
            continue;
        }
        if crate::artifact::validate_version(&path, &old).is_err() {
            continue;
        }
        let mut allowed: BTreeSet<PathBuf> =
            old.assets.iter().map(|a| PathBuf::from(&a.path)).collect();
        allowed.extend(
            ["manifest.json", "cover.jpg"]
                .into_iter()
                .map(PathBuf::from),
        );
        if include_extracted_exports(&path, &old, &mut allowed).is_err() {
            continue;
        }
        let directories: BTreeSet<PathBuf> = allowed
            .iter()
            .flat_map(|p| {
                p.ancestors()
                    .skip(1)
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf)
            })
            .collect();
        let mut queue = vec![path.clone()];
        let mut owned = true;
        while let Some(dir) = queue.pop() {
            for item in std::fs::read_dir(dir)? {
                let item = item?;
                let p = item.path();
                if ordinary_directory(&p) {
                    if !directories.contains(p.strip_prefix(&path)?) {
                        owned = false;
                        break;
                    }
                    queue.push(p);
                } else if !item.file_type()?.is_file() || !allowed.contains(p.strip_prefix(&path)?)
                {
                    owned = false;
                    break;
                }
            }
            if !owned {
                break;
            }
        }
        if !owned {
            continue;
        }
        let resolved = path.canonicalize()?;
        ensure!(
            resolved.parent() == Some(canonical.as_path()) && resolved != current.canonicalize()?,
            "Cleanup path escaped owned versions"
        );
        std::fs::remove_dir_all(&resolved)?;
        removed.push(path);
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        artifact,
        fetch::VideoMeta,
        timeline::{Section, TranscriptEvent},
    };
    use std::path::Path;

    fn publish(root: &Path, id: &str, partial: bool) -> artifact::Target {
        let work = root.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let target = artifact::Target {
            task_id: id.into(),
            course_id: "course-a".into(),
            source_id: "source-a".into(),
            version_id: id.into(),
            course_dir: root.join("课程"),
        };
        let meta = VideoMeta {
            title: "概率:随机事件".into(),
            uploader: String::new(),
            duration: 1.,
            webpage_url: String::new(),
            extractor: "local".into(),
            id: "source-a".into(),
        };
        let section = Section {
            t: 0.,
            end: 1.,
            image: String::new(),
            speech: vec![TranscriptEvent {
                start: 0.,
                end: 1.,
                text: "保留这段讲解。".into(),
                raw: None,
            }],
        };
        let mut outcomes = artifact::Outcomes::default();
        if partial {
            outcomes.proofreading = artifact::Outcome::failed("format");
        }
        artifact::publish_blocking(
            &target,
            &work,
            &meta,
            &[section],
            None,
            &[crate::config::OutputFormat::Md],
            outcomes,
        )
        .unwrap();
        target
    }

    #[test]
    fn renamed_entries_remove_only_unchanged_owned_files() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("旧标题.html");
        std::fs::write(&old, "published").unwrap();
        let marker = serde_json::json!({"name":"旧标题.html","sha256":crate::execution::file_digest(&old).unwrap()});
        remove_previous_entry(root.path(), Some(&marker), "新标题.html").unwrap();
        assert!(!old.exists());
        std::fs::write(&old, "user edits").unwrap();
        remove_previous_entry(root.path(), Some(&marker), "新标题.html").unwrap();
        assert_eq!(std::fs::read_to_string(old).unwrap(), "user edits");
    }

    #[test]
    fn courses_have_readable_names_and_duplicate_titles_never_overwrite() {
        let root = tempfile::tempdir().unwrap();
        let a = course_directory(root.path(), "course-a", "概率:随机事件").unwrap();
        let b = course_directory(root.path(), "course-b", "概率:随机事件").unwrap();
        assert_eq!(a.file_name().unwrap(), "概率-随机事件－课程资料");
        assert_ne!(a, b);
        assert_eq!(
            course_directory(root.path(), "course-a", "改过名字").unwrap(),
            a
        );
        assert!(
            course_directory(root.path(), "course-c", "../CON")
                .unwrap()
                .starts_with(root.path())
        );
    }

    #[test]
    fn readable_versions_are_resolved_by_stable_id_and_have_a_reading_entry() {
        let root = tempfile::tempdir().unwrap();
        let target = publish(root.path(), "task-a", false);
        assert!(
            !target
                .version_dir()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("task-a")
        );
        assert_eq!(
            find_version(&target.course_dir, "task-a").unwrap(),
            target.version_dir()
        );
        let pointer: artifact::CurrentVersion =
            serde_json::from_slice(&std::fs::read(target.course_dir.join("current.json")).unwrap())
                .unwrap();
        assert!(target.course_dir.join(pointer.manifest).is_file());
        assert!(
            target
                .course_dir
                .join("概率-随机事件－点击阅读.html")
                .is_file()
        );
        let group: serde_json::Value = serde_json::from_slice(
            &std::fs::read(target.course_dir.join("发给AI讲解/.course-id.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            group,
            serde_json::json!({"schema":1,"id":format!("{}:chatgpt",target.course_id)})
        );
        let archive = target
            .course_dir
            .join("发给AI讲解/概率-随机事件－AI学习包.zip");
        let before = std::fs::read(&archive).unwrap();
        std::fs::write(
            target.course_dir.join("发给AI讲解/.course-id.json"),
            br#"{"schema":1,"id":"another:chatgpt"}"#,
        )
        .unwrap();
        let document: artifact::Document = serde_json::from_slice(
            &std::fs::read(target.version_dir().join("document.json")).unwrap(),
        )
        .unwrap();
        assert!(
            crate::ai_bundle::publish_entry_with_prompt(
                &target.course_dir,
                &target.version_dir(),
                &document,
                Some("new prompt")
            )
            .is_err()
        );
        assert_eq!(std::fs::read(archive).unwrap(), before);
    }

    #[test]
    fn only_superseded_failed_results_are_removed_after_success() {
        let root = tempfile::tempdir().unwrap();
        let failed = publish(root.path(), "task-failed", true);
        let failed_path = failed.version_dir();
        let good = publish(root.path(), "task-good", false);
        let good_path = good.version_dir();
        assert!(
            prune_failed_versions(&good_path, std::slice::from_ref(&failed_path))
                .unwrap()
                .is_empty()
        );
        let removed = prune_failed_versions(&good_path, &[]).unwrap();
        assert_eq!(removed, vec![failed_path.clone()]);
        assert!(!failed_path.exists());
        assert!(good_path.is_dir());
        let newer = publish(root.path(), "task-later-failed", true);
        assert!(
            prune_failed_versions(&newer.version_dir(), &[])
                .unwrap()
                .is_empty()
        );
        assert!(good_path.is_dir());
    }

    #[test]
    fn cleanup_keeps_user_files_and_a_damaged_replacement_cannot_delete_old_results() {
        let root = tempfile::tempdir().unwrap();
        let failed = publish(root.path(), "task-failed", true);
        let old = failed.version_dir();
        std::fs::write(old.join("我的补充.txt"), "keep").unwrap();
        let good = publish(root.path(), "task-good", false);
        let new = good.version_dir();
        assert!(prune_failed_versions(&new, &[]).unwrap().is_empty());
        std::fs::remove_file(old.join("我的补充.txt")).unwrap();
        std::fs::write(new.join("course.md"), "damaged").unwrap();
        assert!(prune_failed_versions(&new, &[]).is_err());
        assert!(old.is_dir());
    }

    #[test]
    fn cleanup_accepts_unchanged_extracted_exports_but_preserves_edited_copies() {
        let root = tempfile::tempdir().unwrap();
        let failed = publish(root.path(), "old", true);
        let old = failed.version_dir();
        let archive = std::fs::File::open(old.join("exports/course.zip")).unwrap();
        let mut archive = zip::ZipArchive::new(archive).unwrap();
        archive.extract(old.join("exports/course")).unwrap();
        let extracted = old.join("exports/course/course.md");
        let original = std::fs::read(&extracted).unwrap();
        std::fs::write(&extracted, "My own added explanation").unwrap();
        let good = publish(root.path(), "good", false);
        assert!(
            prune_failed_versions(&good.version_dir(), &[])
                .unwrap()
                .is_empty()
        );
        std::fs::write(extracted, original).unwrap();
        assert_eq!(
            prune_failed_versions(&good.version_dir(), &[]).unwrap(),
            vec![old]
        );
    }
}
