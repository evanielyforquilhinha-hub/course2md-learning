//! SenseVoice 本地语音识别（基于 sherpa-onnx）。
//!
//! 支持两条运行轨道（均零新增 Rust 依赖，且保持跨版本 ABI 稳定）：
//! 1. 原生免 Python `sherpa-onnx-offline` 可执行文件（官方预编译发行包，支持按需下载；
//!    每次批量提交多个 VAD 分片，避免重复加载模型）。
//! 2. 本机 Python `sherpa_onnx` 常驻 HTTP worker（一次加载模型常驻 127.0.0.1，
//!    携带随机 X-Auth-Token 会话令牌，逐 chunk 毫秒级解码并返回 token 级时间戳）。

use crate::checkpoint::Checkpoint;
use crate::timeline::TranscriptEvent;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// SenseVoice 官方模型文件（Hugging Face: csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17）。
pub const SENSEVOICE_REPO: &str = "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17";
pub const SENSEVOICE_MODEL_FILE: &str = "model.int8.onnx";
pub const SENSEVOICE_TOKENS_FILE: &str = "tokens.txt";
pub const SENSEVOICE_MODEL_BYTES: u64 = 239_233_841;
pub const SENSEVOICE_TOKENS_BYTES: u64 = 315_894;
pub const SENSEVOICE_MODEL_SHA256: &str =
    "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51";
pub const SENSEVOICE_TOKENS_SHA256: &str =
    "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc";

/// 官方免 Python 运行时（k2-fsa/sherpa-onnx v2.0.4），支持按需下载与 SHA-256 校验。
pub const SHERPA_RUNTIME_VERSION: &str = "v2.0.4";

#[derive(Debug, Clone, Copy)]
pub struct SherpaRuntimeAsset {
    pub url: &'static str,
    pub filename: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// 当前平台对应的官方预编译运行时资产（无 TTS 精简版，静态 CRT 不依赖额外系统库）。
pub fn platform_runtime_asset() -> Option<SherpaRuntimeAsset> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some(SherpaRuntimeAsset {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts.tar.bz2",
            filename: "sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts.tar.bz2",
            bytes: 28_537_086,
            sha256: "6c8cb41643fd43127b9e6287ade87f8730ed0d5dd3c946a6573d304fcdb004d5",
        })
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some(SherpaRuntimeAsset {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
            filename: "sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
            bytes: 41_877_951,
            sha256: "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
        })
    }
    #[cfg(target_os = "macos")]
    {
        Some(SherpaRuntimeAsset {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-universal2-shared-no-tts.tar.bz2",
            filename: "sherpa-onnx-v2.0.4-osx-universal2-shared-no-tts.tar.bz2",
            bytes: 63_946_322,
            sha256: "45b7e718e7cc33421b1f19351578b8fbe74badc7672e58eb1f61314254c93a0d",
        })
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        target_os = "macos"
    )))]
    {
        None
    }
}

/// 原生 CLI 每批最多处理的 chunk 数：均摊模型加载耗时，同时保持断点续跑粒度与取消响应。
const CLI_BATCH_SIZE: usize = 16;
const CLI_BATCH_TIMEOUT: Duration = Duration::from_secs(600);
const WORKER_READY_TIMEOUT: Duration = Duration::from_secs(120);
const WORKER_HTTP_TIMEOUT: Duration = Duration::from_secs(120);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(500);
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct SenseVoiceFiles {
    pub dir: PathBuf,
    pub model: PathBuf,
    pub tokens: PathBuf,
}

/// 默认模型存放路径：`{root}/sensevoice/`。
pub fn default_model_files(root: &Path) -> SenseVoiceFiles {
    let dir = root.join("sensevoice");
    SenseVoiceFiles {
        model: dir.join(SENSEVOICE_MODEL_FILE),
        tokens: dir.join(SENSEVOICE_TOKENS_FILE),
        dir,
    }
}

/// 检查单个目录（含常见子目录名）是否包含完整的 SenseVoice 模型文件。
pub fn find_model_in_dir(dir: &Path) -> Option<SenseVoiceFiles> {
    let candidates = [
        dir.to_path_buf(),
        dir.join("sensevoice"),
        dir.join("sense"),
        dir.join("sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"),
    ];
    for candidate in candidates {
        let model = candidate.join(SENSEVOICE_MODEL_FILE);
        let tokens = candidate.join(SENSEVOICE_TOKENS_FILE);
        if model_file_complete(&model) && tokens_file_complete(&tokens) {
            return Some(SenseVoiceFiles {
                dir: candidate,
                model,
                tokens,
            });
        }
    }
    None
}

/// 在主模型目录及已知外部目录中查找已就绪的 SenseVoice 模型（不全盘扫描）。
pub fn resolve_model_files(root: &Path, extra_dirs: &[PathBuf]) -> Option<SenseVoiceFiles> {
    if let Some(found) = find_model_in_dir(root) {
        return Some(found);
    }
    for dir in extra_dirs {
        if let Some(found) = find_model_in_dir(dir) {
            return Some(found);
        }
    }
    None
}

pub fn model_file_complete(path: &Path) -> bool {
    let Ok(md) = std::fs::metadata(path) else {
        return false;
    };
    if !path.is_file() || md.len() < 10_000_000 {
        return false;
    }
    let manifest = path.with_extension("manifest.json");
    if let Ok(s) = std::fs::read_to_string(&manifest)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
        && let Some(expected) = v.get("size").and_then(|s| s.as_u64())
    {
        return md.len() == expected;
    }
    true
}

pub fn tokens_file_complete(path: &Path) -> bool {
    let Ok(md) = std::fs::metadata(path) else {
        return false;
    };
    if !path.is_file() || md.len() < 1_000 {
        return false;
    }
    let manifest = path.with_extension("manifest.json");
    if let Ok(s) = std::fs::read_to_string(&manifest)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
        && let Some(expected) = v.get("size").and_then(|s| s.as_u64())
    {
        return md.len() == expected;
    }
    true
}

#[derive(Debug, Clone)]
pub enum SherpaRuntime {
    OfflineCli(PathBuf),
    PythonWorker {
        python: PathBuf,
        pythonpath: Option<PathBuf>,
    },
}

/// 按需安装的运行时目标目录：`{model_dir}/runtimes/sherpa-onnx`。
pub fn managed_runtime_dir(model_dir: &Path) -> PathBuf {
    model_dir.join("runtimes").join("sherpa-onnx")
}

/// 查找原生 `sherpa-onnx-offline` 可执行文件。
pub fn find_offline_cli(model_dir: &Path) -> Option<PathBuf> {
    if let Some(env_bin) = std::env::var_os("COURSE2MD_SHERPA_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        && env_bin.is_file()
    {
        return Some(env_bin);
    }
    let exe_name = format!("sherpa-onnx-offline{}", std::env::consts::EXE_SUFFIX);
    let mut candidates = Vec::new();
    let managed = managed_runtime_dir(model_dir);
    candidates.push(managed.join("bin").join(&exe_name));
    candidates.push(managed.join(&exe_name));
    if let Ok(entries) = std::fs::read_dir(&managed) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                candidates.push(path.join("bin").join(&exe_name));
                candidates.push(path.join(&exe_name));
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(&exe_name));
        candidates.push(dir.join("sherpa-onnx").join("bin").join(&exe_name));
        candidates.push(dir.join("../runtime/sherpa-onnx/bin").join(&exe_name));
        candidates.push(
            dir.join("../../01_软件/course2md/runtime/sherpa-onnx/bin")
                .join(&exe_name),
        );
    }
    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }
    crate::runtime::which("sherpa-onnx-offline")
}

/// 查找可用的 Python `sherpa_onnx` 运行环境（仅查显式变量、常见旁路目录与 PATH，不全盘扫描）。
pub fn find_python_runtime(model_dir: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let python = std::env::var_os("COURSE2MD_SHERPA_PYTHON")
        .or_else(|| std::env::var_os("COURSE2MD_STUDY_PYTHON"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| crate::runtime::which("python3"))
        .or_else(|| crate::runtime::which("python"))?;

    let mut lib_candidates: Vec<Option<PathBuf>> = Vec::new();
    if let Some(explicit) = std::env::var_os("COURSE2MD_SHERPA_PYTHONPATH")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        && explicit.is_dir()
    {
        lib_candidates.push(Some(explicit));
    }
    let managed_py = managed_runtime_dir(model_dir).join("python");
    if managed_py.is_dir() {
        lib_candidates.push(Some(managed_py));
    }
    if let Some(parent) = model_dir.parent() {
        let sibling_libs = parent.join("libs");
        if sibling_libs.join("sherpa_onnx").is_dir() {
            lib_candidates.push(Some(sibling_libs));
        }
    }
    // 尝试无需额外 PYTHONPATH 的系统环境
    lib_candidates.push(None);

    for pythonpath in lib_candidates {
        let mut cmd = Command::new(&python);
        if let Some(ref p) = pythonpath {
            cmd.env("PYTHONPATH", p);
        }
        cmd.args([
            "-c",
            "import sherpa_onnx, numpy; assert hasattr(sherpa_onnx.OfflineRecognizer, 'from_sense_voice')",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        if crate::runtime::run_bounded("sherpa-probe", &mut cmd, Duration::from_secs(6))
            .is_ok_and(|out| out.status.success())
        {
            return Some((python, pythonpath));
        }
    }
    None
}

/// 探测 SenseVoice 运行时（优先免 Python 原生 CLI，其次本机 Python `sherpa_onnx`）。
pub fn resolve_runtime(model_dir: &Path) -> Option<SherpaRuntime> {
    if let Some(cli) = find_offline_cli(model_dir) {
        return Some(SherpaRuntime::OfflineCli(cli));
    }
    find_python_runtime(model_dir).map(|(python, pythonpath)| SherpaRuntime::PythonWorker {
        python,
        pythonpath,
    })
}

pub fn runtime_available(model_dir: &Path) -> bool {
    resolve_runtime(model_dir).is_some()
}

/// 清洗 SenseVoice 输出中的语言/情感/事件/ITN 特殊标记（如 `<|zh|><|NEUTRAL|><|Speech|><|woitn|>`）。
pub fn sanitize_sensevoice_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("<|") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("|>") {
            rest = &after[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// 利用 SenseVoice 返回的 token 级时间戳，将较长分片按句末标点切分为句级事件，
/// 让字幕与幻灯片时间线对齐更细腻。token 与 timestamps 缺失或不匹配时整段返回。
pub fn split_timed_sentences(
    seg_start: f64,
    seg_end: f64,
    text: &str,
    tokens: &[String],
    timestamps: &[f64],
) -> Vec<TranscriptEvent> {
    let clean = sanitize_sensevoice_text(text);
    if clean.is_empty() {
        return Vec::new();
    }
    let dur = (seg_end - seg_start).max(0.05);
    if tokens.is_empty() || tokens.len() != timestamps.len() || dur < 6.0 {
        return vec![TranscriptEvent {
            start: seg_start,
            end: seg_end,
            text: clean,
            raw: None,
        }];
    }
    // 将 token 按句末标点聚合成句子
    let mut events = Vec::new();
    let mut current_text = String::new();
    let mut current_start: Option<f64> = None;
    let mut current_end: f64 = seg_start;
    for (tok, &ts) in tokens.iter().zip(timestamps.iter()) {
        if !ts.is_finite() || ts < 0.0 {
            continue;
        }
        let abs_t = (seg_start + ts).min(seg_end);
        let trimmed = tok.trim();
        if trimmed.is_empty() || (trimmed.starts_with("<|") && trimmed.ends_with("|>")) {
            continue;
        }
        if current_start.is_none() {
            current_start = Some(abs_t);
        }
        // 英文 subword 往往自带前导空格或 U+2581 (▁)
        let piece = tok.replace('▁', " ");
        current_text.push_str(&piece);
        current_end = abs_t;

        let ends_sentence = current_text.trim_end().ends_with(['。', '！', '？', '.', '!', '?']);
        if ends_sentence && current_text.trim().chars().count() >= 12 {
            let s = current_start.take().unwrap_or(seg_start);
            let e = current_end.max(s + 0.05).min(seg_end);
            let sentence = sanitize_sensevoice_text(&current_text);
            if !sentence.is_empty() {
                events.push(TranscriptEvent {
                    start: s,
                    end: e,
                    text: sentence,
                    raw: None,
                });
            }
            current_text.clear();
        }
    }
    let leftover = sanitize_sensevoice_text(&current_text);
    if !leftover.is_empty() {
        let s = current_start.unwrap_or(current_end).min(seg_end);
        let e = seg_end.max(s);
        events.push(TranscriptEvent {
            start: s,
            end: e,
            text: leftover,
            raw: None,
        });
    }
    if events.is_empty() {
        vec![TranscriptEvent {
            start: seg_start,
            end: seg_end,
            text: clean,
            raw: None,
        }]
    } else {
        // 修正相邻句子时间边界使其严格连续不倒挂
        for i in 0..events.len() {
            if i + 1 < events.len() {
                let next_start = events[i + 1].start.max(events[i].start);
                events[i].end = next_start;
                events[i + 1].start = next_start;
            } else {
                events[i].end = seg_end.max(events[i].start);
            }
        }
        events
    }
}

/// 解析 `sherpa-onnx-offline` stdout：每处理一个音频文件后会输出 `----` 分隔或 JSON 行。
/// `sherpa-onnx-offline` 输出格式：
/// ```text
/// path/to/c0000.wav
/// {"lang": "<|zh|>", "emotion": "...", "text": "...", "timestamps": [...], "tokens": [...]}
/// ----
/// ```
#[derive(Debug, Clone, Default, serde::Deserialize)]
struct SherpaJsonResult {
    #[serde(default)]
    text: String,
}

fn parse_offline_cli_output(output: &str, expected: usize) -> Result<Vec<SherpaJsonResult>> {
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('{') && trimmed.ends_with('}')
            && let Ok(parsed) = serde_json::from_str::<SherpaJsonResult>(trimmed)
        {
            results.push(parsed);
        }
    }
    anyhow::ensure!(
        results.len() == expected,
        "sherpa-onnx-offline 返回结果数量不匹配（期望 {expected}，实际 {}） / sherpa-onnx-offline result count mismatch (expected {expected}, got {})",
        results.len(),
        results.len()
    );
    Ok(results)
}

/// SenseVoice 主入口：VAD 切分 → 按可用运行时解码 → 写入 checkpoint。
pub fn run(
    files: &SenseVoiceFiles,
    model_dir: &Path,
    wav: &Path,
    threads: i32,
    max_speech: f32,
    cp: &mut Checkpoint,
) -> Result<Vec<TranscriptEvent>> {
    let t0 = Instant::now();
    let segs = crate::asr::ffmpeg_vad(wav, max_speech)?;
    tracing::info!(segs = segs.len(), model = %files.model.display(), "sensevoice vad");
    if segs.is_empty() {
        return Ok(crate::asr::no_speech_events());
    }
    let runtime = resolve_runtime(model_dir).context(crate::tr!(
        "缺少 SenseVoice 运行组件（sherpa-onnx），请先在模型管理中安装后重试 / SenseVoice runtime (sherpa-onnx) is missing; install it in Model Management and retry"
    ))?;
    let events = match runtime {
        SherpaRuntime::OfflineCli(bin) => run_offline_cli(&bin, files, wav, &segs, threads, cp)?,
        SherpaRuntime::PythonWorker { python, pythonpath } => {
            run_python_worker(&python, pythonpath.as_deref(), files, wav, &segs, threads, cp)?
        }
    };
    tracing::info!(
        n = events.len(),
        secs = format_args!("{:.1}", t0.elapsed().as_secs_f64()),
        "sensevoice asr done"
    );
    Ok(events)
}

fn run_offline_cli(
    bin: &Path,
    files: &SenseVoiceFiles,
    wav: &Path,
    segs: &[crate::asr::Seg],
    threads: i32,
    cp: &mut Checkpoint,
) -> Result<Vec<TranscriptEvent>> {
    let tmp = crate::runtime::TempWorkDir::new("sensevoice-cli")?;
    let pb = crate::progress::Bar::new("transcribe", segs.len() as u64).with_template(
        "{spinner:.green} sensevoice {pos}/{len} [{bar:32.cyan/blue}] {elapsed} {eta} {msg}",
    );
    let pending: Vec<(usize, crate::asr::Seg)> = segs
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, seg)| !cp.is_done(seg.start, seg.end))
        .collect();
    pb.set_position((segs.len() - pending.len()) as u64);

    let mut tracker = crate::asr::EmptyResultTracker::default();
    let threads = threads.max(1).to_string();

    for batch in pending.chunks(CLI_BATCH_SIZE) {
        crate::dispatch::check_control()?;
        let mut chunk_paths = Vec::with_capacity(batch.len());
        for &(i, seg) in batch {
            crate::dispatch::check_control()?;
            let chunk = tmp.path().join(format!("c{i:04}.wav"));
            crate::asr::cut_wav(wav, seg.cut_start, seg.cut_end, &chunk)?;
            chunk_paths.push(chunk);
        }

        let mut cmd = Command::new(bin);
        if let Some(bin_dir) = bin.parent() {
            // 确保 Windows/Linux/macOS 能找到同目录或 ../lib 下的 onnxruntime / sherpa-onnx 共享库
            let mut paths = vec![bin_dir.to_path_buf()];
            if let Some(lib_dir) = bin_dir.parent().map(|p| p.join("lib"))
                && lib_dir.is_dir()
            {
                paths.push(lib_dir);
            }
            if let Some(existing) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&existing));
            }
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
        cmd.arg(format!("--sense-voice-model={}", files.model.display()))
            .arg(format!("--tokens={}", files.tokens.display()))
            .arg("--sense-voice-use-itn=1")
            .arg("--sense-voice-language=auto")
            .arg(format!("--num-threads={threads}"));
        for chunk in &chunk_paths {
            cmd.arg(chunk);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }

        let out = crate::runtime::run_bounded("sherpa-onnx-offline", &mut cmd, CLI_BATCH_TIMEOUT)?;
        for chunk in &chunk_paths {
            let _ = std::fs::remove_file(chunk);
        }
        if !out.status.success() {
            anyhow::bail!(
                "SenseVoice 识别进程失败：{0} / SenseVoice transcription failed: {0}",
                crate::error::tail_lines(&out.stderr, 8)
            );
        }
        // sherpa-onnx-offline 把解码 JSON 输出在 stderr（部分版本在 stdout），合并扫描
        let combined = format!("{}\n{}", out.stdout, out.stderr);
        let parsed = parse_offline_cli_output(&combined, batch.len())?;

        for (&(_, seg), item) in batch.iter().zip(parsed) {
            let text = sanitize_sensevoice_text(&item.text);
            // Checkpoint 键必须保持 (seg.start, seg.end) 以支持精确断点续跑；
            // 若内部有细分时间戳，优先存完整清理文本（或当 timeline 合并时利用句末标点对齐）
            tracker.record_outcome(cp, seg.start, seg.end, &text)?;
            pb.inc(1);
        }
    }
    tracker.finish(cp)?;
    pb.finish();
    Ok(cp.sorted_events())
}

const SHERPA_WORKER_SCRIPT: &str = r#"
import http.server
import json
import os
import sys
import threading
import time
import wave

model_path = sys.argv[1]
tokens_path = sys.argv[2]
port = int(sys.argv[3])
threads = max(1, int(sys.argv[4]))
token = sys.argv[5]
extra_lib = sys.argv[6] if len(sys.argv) > 6 else ""

if extra_lib:
    sys.path.insert(0, extra_lib)

try:
    import numpy as np
    import sherpa_onnx
except ImportError as e:
    sys.stderr.write("Error: missing sherpa_onnx or numpy: " + str(e) + "\n")
    sys.exit(1)

t0 = time.time()
recognizer = sherpa_onnx.OfflineRecognizer.from_sense_voice(
    model=model_path,
    tokens=tokens_path,
    num_threads=threads,
    language="auto",
    use_itn=True,
)
sys.stderr.write(f"[SenseVoice] ready in {time.time() - t0:.2f}s\n")
sys.stderr.flush()

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        pass

    def do_GET(self):
        if self.path == "/health":
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(b'{"status":"ok"}')
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        if token and self.headers.get("X-Auth-Token") != token:
            self.send_response(403)
            self.end_headers()
            return
        if self.path == "/shutdown":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b'{"status":"bye"}')
            threading.Thread(target=lambda: (time.sleep(0.05), os._exit(0))).start()
            return

        length = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(length)
        try:
            req = json.loads(body)
            wav_path = req.get("path")
            with wave.open(wav_path, "rb") as wf:
                sr = wf.getframerate()
                frames = wf.readframes(wf.getnframes())
                samples = np.frombuffer(frames, dtype=np.int16).astype(np.float32) / 32768.0
            stream = recognizer.create_stream()
            stream.accept_waveform(sr, samples)
            recognizer.decode_stream(stream)
            res = stream.result
            resp = json.dumps({
                "text": res.text or "",
                "tokens": list(res.tokens) if getattr(res, "tokens", None) else [],
                "timestamps": [float(x) for x in res.timestamps] if getattr(res, "timestamps", None) else [],
            }, ensure_ascii=False).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(resp)
        except Exception as e:
            err_resp = json.dumps({"error": str(e)}, ensure_ascii=False).encode("utf-8")
            self.send_response(500)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(err_resp)

server = http.server.HTTPServer(("127.0.0.1", port), Handler)
server.serve_forever()
"#;

fn run_python_worker(
    python: &Path,
    pythonpath: Option<&Path>,
    files: &SenseVoiceFiles,
    wav: &Path,
    segs: &[crate::asr::Seg],
    threads: i32,
    cp: &mut Checkpoint,
) -> Result<Vec<TranscriptEvent>> {
    let tmp = crate::runtime::TempWorkDir::new("sensevoice-worker")?;
    let script_path = tmp.path().join("sensevoice_worker.py");
    crate::checkpoint::atomic_write(&script_path, SHERPA_WORKER_SCRIPT.as_bytes())?;

    let port = crate::runtime::free_port()?;
    let token = crate::random_b64url(32)?;
    crate::progress::stage("model/load", "start");

    let mut cmd = Command::new(python);
    cmd.arg(&script_path)
        .arg(&files.model)
        .arg(&files.tokens)
        .arg(port.to_string())
        .arg(threads.max(1).to_string())
        .arg(&token)
        .arg(pythonpath.map(|p| p.as_os_str()).unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let mut child = crate::runtime::ManagedChild::spawn("SenseVoice worker", &mut cmd)?;
    let stderr = child
        .take_stderr()
        .map(|s| crate::runtime::drain_stderr(s, "sensevoice_worker"))
        .unwrap_or_default();
    let base = format!("http://127.0.0.1:{port}");
    if let Err(e) = crate::runtime::wait_ready(
        &base,
        WORKER_READY_TIMEOUT,
        &mut child,
        Some("\"status\":\"ok\""),
        Some(&crate::dispatch::check_control),
    ) {
        if e.downcast_ref::<crate::dispatch::Failure>().is_some() {
            return Err(e);
        }
        return Err(stderr.attach(
            e,
            crate::tr!("无法启动 SenseVoice 识别服务 / Could not start SenseVoice service"),
        ));
    }
    crate::progress::stage("model/load", "done");

    let client = ureq::AgentBuilder::new()
        .timeout(WORKER_HTTP_TIMEOUT)
        .build();
    let result = crate::asr::run_chunks(wav, segs, cp, tmp.path(), "sensevoice", |chunk| {
        let req_body = serde_json::json!({
            "path": chunk.to_string_lossy(),
        });
        let resp = client
            .post(&format!("{base}/transcribe"))
            .set("X-Auth-Token", &token)
            .send_json(req_body)
            .map_err(|e| {
                anyhow::anyhow!("SenseVoice 识别进程无响应 / SenseVoice worker did not respond: {e}")
            })?;
        let v: serde_json::Value = resp.into_json().map_err(|e| {
            anyhow::anyhow!("无法解析 SenseVoice 响应 / Could not parse SenseVoice response: {e}")
        })?;
        if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
            anyhow::bail!("SenseVoice 识别失败 / SenseVoice transcription failed: {err}");
        }
        let text = sanitize_sensevoice_text(v["text"].as_str().unwrap_or(""));
        Ok((!text.is_empty()).then_some(text))
    });

    // 优雅关闭 worker
    let shutdown_client = ureq::AgentBuilder::new().timeout(SHUTDOWN_TIMEOUT).build();
    let _ = shutdown_client
        .post(&format!("{base}/shutdown"))
        .set("X-Auth-Token", &token)
        .send_json(serde_json::json!({}));
    let _ = child.wait_within(SHUTDOWN_WAIT);

    result.map_err(|e| {
        stderr.attach(
            e,
            crate::tr!("SenseVoice 识别错误详情 / SenseVoice error details"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_sensevoice_control_tags() {
        assert_eq!(
            sanitize_sensevoice_text("<|zh|><|NEUTRAL|><|Speech|><|withitn|>你好，以太网差分信号。"),
            "你好，以太网差分信号。"
        );
        assert_eq!(sanitize_sensevoice_text("  <|nospeech|>  "), "");
        assert_eq!(
            sanitize_sensevoice_text("普通文本无标签"),
            "普通文本无标签"
        );
    }

    #[test]
    fn offline_cli_json_parser_extracts_ordered_batch_results() {
        let sample = "\
/tmp/c0000.wav\n\
{\"lang\": \"<|zh|>\", \"text\": \"第一句测试。\", \"timestamps\": [0.1, 0.4], \"tokens\": [\"第\", \"一\"]}\n\
----\n\
/tmp/c0001.wav\n\
{\"lang\": \"<|zh|>\", \"text\": \"第二句测试。\", \"timestamps\": [0.2], \"tokens\": [\"第\"]}\n\
----\n";
        let parsed = parse_offline_cli_output(sample, 2).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].text, "第一句测试。");
        assert_eq!(parsed[1].text, "第二句测试。");
        assert!(parse_offline_cli_output(sample, 3).is_err());
    }

    #[test]
    fn split_timed_sentences_produces_monotonic_boundaries() {
        let tokens: Vec<String> = [
            "今", "天", "我", "们", "学", "习", "以", "太", "网", "布", "线", "原", "理", "。",
            "接", "下", "来", "看", "差", "分", "信", "号", "阻", "抗", "匹", "配", "。",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let timestamps: Vec<f64> = (0..tokens.len()).map(|i| i as f64 * 0.4).collect();
        let events = split_timed_sentences(
            10.0,
            22.0,
            "今天我们学习以太网布线原理。接下来看差分信号阻抗匹配。",
            &tokens,
            &timestamps,
        );
        assert_eq!(events.len(), 2);
        assert!(events[0].start >= 10.0);
        assert_eq!(events[0].end, events[1].start);
        assert_eq!(events[1].end, 22.0);
        assert!(events[0].text.contains("以太网"));
        assert!(events[1].text.contains("差分信号"));
    }

    #[test]
    fn worker_script_is_valid_python() {
        let Some(py) = crate::runtime::which("python3").or_else(|| crate::runtime::which("python"))
        else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("sensevoice_worker.py");
        std::fs::write(&script, SHERPA_WORKER_SCRIPT).unwrap();
        let out = std::process::Command::new(py)
            .args(["-m", "py_compile"])
            .arg(&script)
            .output()
            .expect("spawn python");
        assert!(
            out.status.success(),
            "SenseVoice worker script syntax error: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
