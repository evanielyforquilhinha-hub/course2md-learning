//! SenseVoice 本地语音识别（基于 sherpa-onnx，支持免 Python 原生 CLI 动态大批次与常驻 Python HTTP worker）。

use crate::checkpoint::Checkpoint;
use crate::timeline::TranscriptEvent;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const SENSEVOICE_REPO: &str = "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17";
pub const SENSEVOICE_MODEL_FILE: &str = "model.int8.onnx";
pub const SENSEVOICE_TOKENS_FILE: &str = "tokens.txt";
pub const SENSEVOICE_MODEL_BYTES: u64 = 239_233_841;
pub const SENSEVOICE_TOKENS_BYTES: u64 = 315_894;
pub const SENSEVOICE_MODEL_SHA256: &str =
    "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51";
pub const SENSEVOICE_TOKENS_SHA256: &str =
    "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc";
pub const SHERPA_RUNTIME_VERSION: &str = "v2.0.4";

/// 单次原生 CLI 批次上限（同时受命令行字节预算 24 KiB 约束，避免频繁冷加载模型并兼容 Windows 32K 限制）。
const CLI_BATCH_MAX: usize = 128;
const CLI_CMDLINE_BUDGET: usize = 24_000;
const CLI_BATCH_TIMEOUT: Duration = Duration::from_secs(900);
const WORKER_READY_TIMEOUT: Duration = Duration::from_secs(120);
const WORKER_HTTP_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy)]
pub struct SherpaRuntimeAsset {
    pub url: &'static str,
    pub filename: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub fn platform_runtime_asset() -> Option<SherpaRuntimeAsset> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Some(SherpaRuntimeAsset {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts.tar.bz2",
        filename: "sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-no-tts.tar.bz2",
        bytes: 28_537_086,
        sha256: "6c8cb41643fd43127b9e6287ade87f8730ed0d5dd3c946a6573d304fcdb004d5",
    });
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Some(SherpaRuntimeAsset {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
        filename: "sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
        bytes: 41_877_951,
        sha256: "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
    });
    #[cfg(target_os = "macos")]
    return Some(SherpaRuntimeAsset {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-universal2-shared-no-tts.tar.bz2",
        filename: "sherpa-onnx-v2.0.4-osx-universal2-shared-no-tts.tar.bz2",
        bytes: 63_946_322,
        sha256: "45b7e718e7cc33421b1f19351578b8fbe74badc7672e58eb1f61314254c93a0d",
    });
    #[allow(unreachable_code)]
    None
}

#[derive(Debug, Clone)]
pub struct SenseVoiceFiles {
    pub dir: PathBuf,
    pub model: PathBuf,
    pub tokens: PathBuf,
}

#[derive(Debug, Clone)]
pub enum SherpaRuntime {
    OfflineCli(PathBuf),
    PythonWorker {
        python: PathBuf,
        pythonpath: Option<PathBuf>,
    },
}

pub fn default_model_files(root: &Path) -> SenseVoiceFiles {
    let dir = root.join("sensevoice");
    SenseVoiceFiles {
        model: dir.join(SENSEVOICE_MODEL_FILE),
        tokens: dir.join(SENSEVOICE_TOKENS_FILE),
        dir,
    }
}

pub fn model_file_complete(path: &Path) -> bool {
    crate::models::file_complete_with_magic(path, 10_000_000, None)
}

pub fn tokens_file_complete(path: &Path) -> bool {
    crate::models::file_complete_with_magic(path, 1_000, None)
}

pub fn find_model_in_dir(dir: &Path) -> Option<SenseVoiceFiles> {
    [
        dir.to_path_buf(),
        dir.join("sensevoice"),
        dir.join("sense"),
        dir.join("sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"),
    ]
    .into_iter()
    .find_map(|c| {
        let (model, tokens) = (c.join(SENSEVOICE_MODEL_FILE), c.join(SENSEVOICE_TOKENS_FILE));
        (model_file_complete(&model) && tokens_file_complete(&tokens)).then_some(SenseVoiceFiles {
            dir: c,
            model,
            tokens,
        })
    })
}

pub fn resolve_model_files(root: &Path, extra_dirs: &[PathBuf]) -> Option<SenseVoiceFiles> {
    std::iter::once(root)
        .chain(extra_dirs.iter().map(PathBuf::as_path))
        .find_map(find_model_in_dir)
}

pub fn managed_runtime_dir(model_dir: &Path) -> PathBuf {
    model_dir.join("runtimes").join("sherpa-onnx")
}

pub fn find_offline_cli(model_dir: &Path) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("COURSE2MD_SHERPA_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let exe = format!("sherpa-onnx-offline{}", std::env::consts::EXE_SUFFIX);
    let managed = managed_runtime_dir(model_dir);
    let mut dirs = vec![managed.join("bin"), managed.clone()];
    if let Ok(entries) = std::fs::read_dir(&managed) {
        for p in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            dirs.push(p.join("bin"));
            dirs.push(p);
        }
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.extend([
            d.clone(),
            d.join("sherpa-onnx/bin"),
            d.join("../runtime/sherpa-onnx/bin"),
            d.join("../../01_软件/course2md/runtime/sherpa-onnx/bin"),
        ]);
    }
    dirs.into_iter()
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
        .or_else(|| crate::runtime::which("sherpa-onnx-offline"))
}

pub fn find_python_runtime(model_dir: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let python = std::env::var_os("COURSE2MD_SHERPA_PYTHON")
        .or_else(|| std::env::var_os("COURSE2MD_STUDY_PYTHON"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| crate::runtime::which("python3"))
        .or_else(|| crate::runtime::which("python"))?;
    let mut libs: Vec<Option<PathBuf>> = [
        std::env::var_os("COURSE2MD_SHERPA_PYTHONPATH")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir()),
        Some(managed_runtime_dir(model_dir).join("python")).filter(|p| p.is_dir()),
        model_dir
            .parent()
            .map(|p| p.join("libs"))
            .filter(|p| p.join("sherpa_onnx").is_dir()),
    ]
    .into_iter()
    .flatten()
    .map(Some)
    .collect();
    libs.push(None);
    for pythonpath in libs {
        let mut cmd = Command::new(&python);
        if let Some(ref p) = pythonpath {
            cmd.env("PYTHONPATH", p);
        }
        cmd.args([
            "-c",
            "import sherpa_onnx, numpy; assert hasattr(sherpa_onnx.OfflineRecognizer, 'from_sense_voice')",
        ]);
        if crate::runtime::run_bounded("sherpa-probe", &mut cmd, Duration::from_secs(6))
            .is_ok_and(|out| out.status.success())
        {
            return Some((python, pythonpath));
        }
    }
    None
}

pub fn resolve_runtime(model_dir: &Path) -> Option<SherpaRuntime> {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::sync::{Mutex, OnceLock};
    type CacheKey = (PathBuf, Option<OsString>, Option<OsString>, Option<OsString>);
    type RuntimeCache = HashMap<CacheKey, (Instant, Option<SherpaRuntime>)>;
    static CACHE: OnceLock<Mutex<RuntimeCache>> = OnceLock::new();
    let key: CacheKey = (
        model_dir.to_path_buf(),
        std::env::var_os("COURSE2MD_SHERPA_BIN"),
        std::env::var_os("COURSE2MD_SHERPA_PYTHON")
            .or_else(|| std::env::var_os("COURSE2MD_STUDY_PYTHON")),
        std::env::var_os("COURSE2MD_SHERPA_PYTHONPATH"),
    );
    // 多目录 Single-flight TTL 缓存：同时消除重复扫描 PATH 与重复拉起 Python 探针，彻底避免 UI 渲染卡顿。
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, cached)) = guard.get(&key)
        && at.elapsed() < Duration::from_secs(15)
    {
        return cached.clone();
    }
    let found = find_offline_cli(model_dir)
        .map(SherpaRuntime::OfflineCli)
        .or_else(|| {
            find_python_runtime(model_dir)
                .map(|(python, pythonpath)| SherpaRuntime::PythonWorker { python, pythonpath })
        });
    if guard.len() >= 64 {
        guard.clear();
    }
    guard.insert(key, (Instant::now(), found.clone()));
    found
}

pub fn runtime_available(model_dir: &Path) -> bool {
    resolve_runtime(model_dir).is_some()
}

/// 清洗 SenseVoice 输出中的语言/情感/事件/ITN 特殊标记（如 `<|zh|><|NEUTRAL|><|Speech|><|withitn|>`）。
pub fn sanitize_sensevoice_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("<|") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("|>") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// 按 token 时间戳将较长分片按句末标点切分为句级事件，确保时间边界严格单调不倒挂。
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
    let fallback = || {
        vec![TranscriptEvent {
            start: seg_start,
            end: seg_end,
            text: clean.clone(),
            raw: None,
        }]
    };
    if tokens.is_empty() || tokens.len() != timestamps.len() || (seg_end - seg_start) < 6.0 {
        return fallback();
    }
    let (mut events, mut cur, mut cur_s, mut cur_e) = (Vec::new(), String::new(), None, seg_start);
    for (tok, &ts) in tokens.iter().zip(timestamps) {
        if !ts.is_finite() || ts < 0.0 {
            continue;
        }
        let t = (seg_start + ts).min(seg_end);
        let tr = tok.trim();
        if tr.is_empty() || (tr.starts_with("<|") && tr.ends_with("|>")) {
            continue;
        }
        cur_s.get_or_insert(t);
        cur.push_str(&tok.replace('▁', " "));
        cur_e = t;
        if cur.trim_end().ends_with(['。', '！', '？', '.', '!', '?'])
            && cur.trim().chars().count() >= 12
        {
            let s = cur_s.take().unwrap_or(seg_start);
            let sentence = sanitize_sensevoice_text(&cur);
            if !sentence.is_empty() {
                events.push(TranscriptEvent {
                    start: s,
                    end: cur_e.max(s + 0.05).min(seg_end),
                    text: sentence,
                    raw: None,
                });
            }
            cur.clear();
        }
    }
    let tail = sanitize_sensevoice_text(&cur);
    if !tail.is_empty() {
        let s = cur_s.unwrap_or(cur_e).min(seg_end);
        events.push(TranscriptEvent {
            start: s,
            end: seg_end.max(s),
            text: tail,
            raw: None,
        });
    }
    if events.is_empty() {
        return fallback();
    }
    for i in 0..events.len() {
        if i + 1 < events.len() {
            let next_s = events[i + 1].start.max(events[i].start);
            events[i].end = next_s;
            events[i + 1].start = next_s;
        } else {
            events[i].end = seg_end.max(events[i].start);
        }
    }
    events
}

#[derive(Debug, Default, serde::Deserialize)]
struct SherpaJsonResult {
    #[serde(default)]
    text: String,
}

fn parse_offline_cli_output(output: &str, expected: usize) -> Result<Vec<SherpaJsonResult>> {
    let results: Vec<_> = output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{') && l.ends_with('}'))
        .filter_map(|l| serde_json::from_str::<SherpaJsonResult>(l).ok())
        .collect();
    anyhow::ensure!(
        results.len() == expected,
        "sherpa-onnx-offline 返回结果数量不匹配（期望 {expected}，实际 {}） / sherpa-onnx-offline result count mismatch (expected {expected}, got {})",
        results.len(),
        results.len()
    );
    Ok(results)
}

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
    let per_arg = tmp.path().as_os_str().len() + 14;
    let batch_size = (CLI_CMDLINE_BUDGET / per_arg.max(1)).clamp(1, CLI_BATCH_MAX);

    for batch in pending.chunks(batch_size) {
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
            let mut paths = vec![bin_dir.to_path_buf()];
            if let Some(lib) = bin_dir.parent().map(|p| p.join("lib")).filter(|p| p.is_dir()) {
                paths.push(lib);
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
            .args(["--sense-voice-use-itn=1", "--sense-voice-language=auto"])
            .arg(format!("--num-threads={threads}"))
            .args(&chunk_paths);

        let out = crate::runtime::run_bounded("sherpa-onnx-offline", &mut cmd, CLI_BATCH_TIMEOUT)?;
        for chunk in &chunk_paths {
            let _ = std::fs::remove_file(chunk);
        }
        anyhow::ensure!(
            out.status.success(),
            "SenseVoice 识别进程失败：{0} / SenseVoice transcription failed: {0}",
            crate::error::tail_lines(&out.stderr, 8)
        );
        let combined = format!("{}\n{}", out.stdout, out.stderr);
        for (&(_, seg), item) in batch.iter().zip(parse_offline_cli_output(&combined, batch.len())?)
        {
            tracker.record_outcome(cp, seg.start, seg.end, &sanitize_sensevoice_text(&item.text))?;
            pb.inc(1);
        }
    }
    tracker.finish(cp)?;
    pb.finish();
    Ok(cp.sorted_events())
}

const SHERPA_WORKER_SCRIPT: &str = r#"import http.server, json, os, sys, threading, time, wave
model, tokens, port, threads, tok = sys.argv[1], sys.argv[2], int(sys.argv[3]), max(1, int(sys.argv[4])), sys.argv[5]
if len(sys.argv) > 6 and sys.argv[6]: sys.path.insert(0, sys.argv[6])
import numpy as np, sherpa_onnx
rec = sherpa_onnx.OfflineRecognizer.from_sense_voice(model=model, tokens=tokens, num_threads=threads, language="auto", use_itn=True)
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send_json(self, code, obj):
        b = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        self.send_json(200, {"status": "ok"}) if self.path == "/health" else self.send_json(404, {})
    def do_POST(self):
        if tok and self.headers.get("X-Auth-Token") != tok: return self.send_json(403, {})
        if self.path == "/shutdown":
            self.send_json(200, {"status": "bye"})
            return threading.Thread(target=lambda: (time.sleep(0.05), os._exit(0))).start()
        try:
            p = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))))["path"]
            with wave.open(p, "rb") as wf:
                sr, samples = wf.getframerate(), np.frombuffer(wf.readframes(wf.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
            s = rec.create_stream(); s.accept_waveform(sr, samples); rec.decode_stream(s)
            self.send_json(200, {"text": s.result.text or ""})
        except Exception as e:
            self.send_json(500, {"error": str(e)})
http.server.HTTPServer(("127.0.0.1", port), H).serve_forever()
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
    let script = tmp.path().join("sensevoice_worker.py");
    crate::checkpoint::atomic_write(&script, SHERPA_WORKER_SCRIPT.as_bytes())?;
    let (port, token) = (crate::runtime::free_port()?, crate::random_b64url(32)?);
    crate::progress::stage("model/load", "start");

    let mut cmd = Command::new(python);
    cmd.args([script.as_os_str(), files.model.as_os_str(), files.tokens.as_os_str()])
        .args([port.to_string(), threads.max(1).to_string(), token.clone()])
        .arg(pythonpath.map(Path::as_os_str).unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    crate::runtime::hide_window(&mut cmd);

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
        Some("\"status\""),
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

    let client = ureq::AgentBuilder::new().timeout(WORKER_HTTP_TIMEOUT).build();
    let result = crate::asr::run_chunks(wav, segs, cp, tmp.path(), "sensevoice", |chunk| {
        let resp = client
            .post(&format!("{base}/transcribe"))
            .set("X-Auth-Token", &token)
            .send_json(serde_json::json!({ "path": chunk.to_string_lossy() }))
            .map_err(|e| anyhow::anyhow!("SenseVoice 识别进程无响应 / SenseVoice worker did not respond: {e}"))?;
        let v: serde_json::Value = resp
            .into_json()
            .map_err(|e| anyhow::anyhow!("无法解析 SenseVoice 响应 / Could not parse SenseVoice response: {e}"))?;
        if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
            anyhow::bail!("SenseVoice 识别失败 / SenseVoice transcription failed: {err}");
        }
        let text = sanitize_sensevoice_text(v["text"].as_str().unwrap_or(""));
        Ok((!text.is_empty()).then_some(text))
    });
    let _ = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(500))
        .build()
        .post(&format!("{base}/shutdown"))
        .set("X-Auth-Token", &token)
        .send_json(serde_json::json!({}));
    let _ = child.wait_within(Duration::from_secs(2));
    result.map_err(|e| {
        stderr.attach(e, crate::tr!("SenseVoice 识别错误详情 / SenseVoice error details"))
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
        assert_eq!(sanitize_sensevoice_text("普通文本无标签"), "普通文本无标签");
    }

    #[test]
    fn offline_cli_json_parser_extracts_ordered_batch_results() {
        let sample = "/tmp/c0.wav\n{\"text\":\"第一句。\"}\n----\n/tmp/c1.wav\n{\"text\":\"第二句。\"}\n";
        let parsed = parse_offline_cli_output(sample, 2).unwrap();
        assert_eq!((parsed[0].text.as_str(), parsed[1].text.as_str()), ("第一句。", "第二句。"));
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
        let ts: Vec<f64> = (0..tokens.len()).map(|i| i as f64 * 0.4).collect();
        let evs = split_timed_sentences(10.0, 22.0, "今天我们学习以太网布线原理。接下来看差分信号阻抗匹配。", &tokens, &ts);
        assert_eq!(evs.len(), 2);
        assert!(evs[0].start >= 10.0 && evs[0].end <= evs[1].start && evs[1].end <= 22.0);
    }

    #[test]
    fn worker_script_is_valid_python() {
        let Some(py) = crate::runtime::which("python3").or_else(|| crate::runtime::which("python")) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("sensevoice_worker.py");
        std::fs::write(&script, SHERPA_WORKER_SCRIPT).unwrap();
        let mut cmd = Command::new(py);
        cmd.args(["-m", "py_compile"]).arg(&script);
        let out = crate::runtime::run_bounded("py-compile", &mut cmd, Duration::from_secs(10)).unwrap();
        assert!(out.status.success(), "{}", out.stderr);
    }
}
