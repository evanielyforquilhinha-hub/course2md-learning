//! Whisper 本地语音识别（基于 whisper.cpp 的 `whisper-cli`，支持 `whisper-small` 与 `whisper-base`）。

use crate::checkpoint::Checkpoint;
use crate::timeline::TranscriptEvent;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const WHISPER_REPO: &str = "ggerganov/whisper.cpp";
pub const WHISPER_SMALL_FILE: &str = "ggml-small-q5_1.bin";
pub const WHISPER_SMALL_BYTES: u64 = 190_085_487;
pub const WHISPER_SMALL_SHA256: &str =
    "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
pub const WHISPER_BASE_FILE: &str = "ggml-base-q5_1.bin";
pub const WHISPER_BASE_BYTES: u64 = 59_707_625;
pub const WHISPER_BASE_SHA256: &str =
    "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898";

const WHISPER_CHUNK_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy)]
pub struct WhisperModelSpec {
    pub id: &'static str,
    pub filename: &'static str,
    pub alt_filenames: &'static [&'static str],
    pub bytes: u64,
    pub sha256: &'static str,
}

pub fn model_spec(model_id: &str) -> Option<WhisperModelSpec> {
    match model_id {
        "whisper-small" => Some(WhisperModelSpec {
            id: "whisper-small",
            filename: WHISPER_SMALL_FILE,
            alt_filenames: &["ggml-small.bin", "small-q5_1.bin"],
            bytes: WHISPER_SMALL_BYTES,
            sha256: WHISPER_SMALL_SHA256,
        }),
        "whisper-base" => Some(WhisperModelSpec {
            id: "whisper-base",
            filename: WHISPER_BASE_FILE,
            alt_filenames: &["base-q5.bin", "ggml-base.bin"],
            bytes: WHISPER_BASE_BYTES,
            sha256: WHISPER_BASE_SHA256,
        }),
        _ => None,
    }
}

pub fn default_model_path(root: &Path, model_id: &str) -> Option<PathBuf> {
    Some(root.join("whisper").join(model_spec(model_id)?.filename))
}

pub fn model_file_complete(path: &Path) -> bool {
    crate::models::file_complete_with_magic(path, 10_000_000, Some(&[b"lmgg", b"ggml"]))
}

pub fn find_model_in_dir(dir: &Path, model_id: &str) -> Option<PathBuf> {
    let spec = model_spec(model_id)?;
    [dir.to_path_buf(), dir.join("whisper"), dir.join("small"), dir.join("base")]
        .into_iter()
        .find_map(|sub| {
            std::iter::once(spec.filename)
                .chain(spec.alt_filenames.iter().copied())
                .map(|name| sub.join(name))
                .find(|p| model_file_complete(p))
        })
}

pub fn resolve_model_path(root: &Path, extra_dirs: &[PathBuf], model_id: &str) -> Option<PathBuf> {
    std::iter::once(root)
        .chain(extra_dirs.iter().map(PathBuf::as_path))
        .find_map(|dir| find_model_in_dir(dir, model_id))
}

pub fn managed_runtime_dir(model_dir: &Path) -> PathBuf {
    model_dir.join("runtimes").join("whisper")
}

pub fn find_whisper_cli(model_dir: &Path) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("COURSE2MD_WHISPER_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let exe = format!("whisper-cli{}", std::env::consts::EXE_SUFFIX);
    let mut dirs = vec![
        managed_runtime_dir(model_dir),
        managed_runtime_dir(model_dir).join("Release"),
    ];
    if let Some(p) = model_dir.parent() {
        dirs.push(p.join("whisper/Release"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.extend([
            d.clone(),
            d.join("whisper"),
            d.join("../runtime/whisper"),
            d.join("../../01_软件/course2md/runtime/whisper"),
        ]);
    }
    dirs.into_iter()
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
        .or_else(|| crate::runtime::which("whisper-cli"))
}

pub fn runtime_available(model_dir: &Path) -> bool {
    find_whisper_cli(model_dir).is_some()
}

pub fn run(
    model_path: &Path,
    model_dir: &Path,
    wav: &Path,
    use_gpu: bool,
    threads: i32,
    max_speech: f32,
    cp: &mut Checkpoint,
) -> Result<Vec<TranscriptEvent>> {
    let t0 = Instant::now();
    let segs = crate::asr::ffmpeg_vad(wav, max_speech)?;
    if segs.is_empty() {
        return Ok(crate::asr::no_speech_events());
    }
    let bin = find_whisper_cli(model_dir).context(crate::tr!(
        "缺少 Whisper 识别程序 whisper-cli，请安装 whisper.cpp 或改用 SenseVoice / whisper-cli is missing; install whisper.cpp or switch to SenseVoice"
    ))?;
    let tmp = crate::runtime::TempWorkDir::new("whisper")?;
    let threads = threads.max(1).to_string();
    let mut counter = 0usize;
    let events = crate::asr::run_chunks(wav, &segs, cp, tmp.path(), "whisper", |chunk| {
        counter += 1;
        let out_prefix = tmp.path().join(format!("w{counter:04}"));
        let mut cmd = Command::new(&bin);
        cmd.arg("-m").arg(model_path).args(["-l", "auto", "-t", &threads]);
        if !use_gpu {
            cmd.arg("-ng");
        }
        cmd.arg("-f").arg(chunk).args(["-otxt", "-of"]).arg(&out_prefix);
        let out = crate::runtime::run_bounded("whisper-cli", &mut cmd, WHISPER_CHUNK_TIMEOUT)?;
        let txt_path = out_prefix.with_extension("txt");
        if !out.status.success() {
            let _ = std::fs::remove_file(&txt_path);
            anyhow::bail!(
                "whisper-cli 识别失败：{0} / whisper-cli transcription failed: {0}",
                crate::error::tail_lines(&out.stderr, 6)
            );
        }
        let text = std::fs::read_to_string(&txt_path)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let _ = std::fs::remove_file(&txt_path);
        Ok((!text.is_empty()).then_some(text))
    })?;
    tracing::info!(n = events.len(), secs = format_args!("{:.1}", t0.elapsed().as_secs_f64()), "whisper asr done");
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ggml_magic_rejects_corrupt_or_small_files() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("ggml-base-q5_1.bin");
        std::fs::write(&small, b"lmgg-short").unwrap();
        assert!(!model_file_complete(&small));

        let mut payload = vec![0u8; 10_000_001];
        payload[..4].copy_from_slice(b"HTML");
        let bad = dir.path().join("bad.bin");
        std::fs::write(&bad, &payload).unwrap();
        assert!(!model_file_complete(&bad));

        payload[..4].copy_from_slice(b"lmgg");
        let ok = dir.path().join("ok.bin");
        std::fs::write(&ok, &payload).unwrap();
        assert!(model_file_complete(&ok));
    }
}
