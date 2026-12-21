//! 模型缓存管理与下载（llama.cpp Qwen3-ASR GGUF）。
//!
//! 默认目录：`~/.cache/course2md/models/`（可用 `--model-dir` / `models download --dir` 覆盖）
//!
//! ```text
//! models/
//!   llama-qwen3-1.7b/
//!     Qwen3-ASR-1.7B-Q8_0.gguf
//!     mmproj-Qwen3-ASR-1.7B-Q8_0.gguf
//! ```

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[path = "model_status.rs"]
pub mod status;

/// 模型按需安装的透明说明（优缺点、实际需下载量、来源与去向）。
#[derive(Debug, Clone)]
pub struct ModelInstallPlan {
    pub id: &'static str,
    pub label: &'static str,
    pub pros: &'static str,
    pub cons: &'static str,
    pub source: String,
    pub destination: PathBuf,
    pub model_download_bytes: u64,
    pub runtime_download_bytes: u64,
    pub total_download_bytes: u64,
    pub found_dir: Option<PathBuf>,
    pub is_external: bool,
}

/// 有限的常见模型目录与用户手选目录（绝不全盘扫描）。
pub fn extra_search_dirs(primary_root: &Path, linked_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if path != primary_root && !dirs.contains(&path) && path.is_dir() {
            dirs.push(path);
        }
    };
    for dir in linked_dirs {
        push_unique(dir.clone());
    }
    // 标准系统缓存目录
    let default_cache = crate::config::cache_dir().join("models");
    push_unique(default_cache);
    if let Some(home) = crate::config::home_dir() {
        push_unique(home.join(".cache").join("course2md").join("models"));
    }
    #[cfg(windows)]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        push_unique(
            PathBuf::from(local_app_data)
                .join("course2md")
                .join("models"),
        );
    }
    // 便携版相对缓存目录（不写死任何用户路径）
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for rel in [
            "models",
            "../models",
            "../../07_模型与缓存/cache/course2md/models",
        ] {
            push_unique(dir.join(rel));
        }
    }
    dirs
}

/// 在主模型目录及已知外部目录中查找已就绪的 Qwen3-ASR GGUF 模型。
pub fn resolve_llama_paths(root: &Path, extra_dirs: &[PathBuf]) -> Option<LlamaAsr> {
    let check_dir = |dir: &Path| -> Option<LlamaAsr> {
        for candidate in [
            dir.join(format!("llama-{LLAMA_MODEL_SLUG}")),
            dir.to_path_buf(),
        ] {
            let p = LlamaAsr {
                model: candidate.join(LLAMA_MODEL_FILE),
                mmproj: candidate.join(LLAMA_MMPROJ_FILE),
            };
            if file_complete(&p.model) && file_complete(&p.mmproj) {
                return Some(p);
            }
        }
        None
    };
    if let Some(found) = check_dir(root) {
        return Some(found);
    }
    for dir in extra_dirs {
        if let Some(found) = check_dir(dir) {
            return Some(found);
        }
    }
    None
}

/// 推荐本地识别模型：优先复用已就绪的千问（Qwen3 1.7B），新装中文用户暂荐 SenseVoice。
/// 返回 `(canonical_model_id, reused_qwen)`。
pub fn recommend_local_model(root: &Path, linked_dirs: &[PathBuf]) -> (&'static str, bool) {
    let extras = extra_search_dirs(root, linked_dirs);
    if resolve_llama_paths(root, &extras).is_some() {
        return (crate::config::DEFAULT_ASR_MODEL, true);
    }
    (crate::config::RECOMMENDED_NEW_LOCAL_MODEL, false)
}

/// 计算指定本地模型的按需安装计划（优缺点、来源、去向、扣除已有文件后的实际需下载量）。
pub fn install_plan(model: &str, root: &Path, linked_dirs: &[PathBuf]) -> ModelInstallPlan {
    let base = hf_base(current_hf_endpoint());
    let extras = extra_search_dirs(root, linked_dirs);
    match model {
        crate::config::SENSEVOICE_MODEL => {
            let found = crate::sherpa::resolve_model_files(root, &extras);
            let default_files = crate::sherpa::default_model_files(root);
            let mut model_bytes = 0u64;
            if found.is_none() {
                if !crate::sherpa::model_file_complete(&default_files.model) {
                    model_bytes += crate::sherpa::SENSEVOICE_MODEL_BYTES;
                }
                if !crate::sherpa::tokens_file_complete(&default_files.tokens) {
                    model_bytes += crate::sherpa::SENSEVOICE_TOKENS_BYTES;
                }
            }
            let runtime_bytes = if crate::sherpa::runtime_available(root) {
                0
            } else {
                crate::sherpa::platform_runtime_asset()
                    .map(|a| a.bytes)
                    .unwrap_or(0)
            };
            let found_dir = found.as_ref().map(|f| f.dir.clone());
            let is_external = found_dir
                .as_ref()
                .is_some_and(|dir| !dir.starts_with(root));
            ModelInstallPlan {
                id: crate::config::SENSEVOICE_MODEL,
                label: "SenseVoice",
                pros: crate::tr!("轻量快速（约 230MB，纯 CPU 极速，内存约 400MB），中文与中英混合表现稳定"),
                cons: crate::tr!("极少数专业生僻术语略逊于 2.4GB 千问模型"),
                source: format!("{base}/{}", crate::sherpa::SENSEVOICE_REPO),
                destination: found_dir.clone().unwrap_or(default_files.dir),
                model_download_bytes: model_bytes,
                runtime_download_bytes: runtime_bytes,
                total_download_bytes: model_bytes + runtime_bytes,
                found_dir,
                is_external,
            }
        }
        "whisper-small" => {
            let spec = crate::whisper::model_spec("whisper-small").expect("spec");
            let found = crate::whisper::resolve_model_path(root, &extras, "whisper-small");
            let model_bytes = if found.is_some() { 0 } else { spec.bytes };
            let found_dir = found.as_ref().and_then(|f| f.parent().map(Path::to_path_buf));
            let is_external = found_dir
                .as_ref()
                .is_some_and(|dir| !dir.starts_with(root));
            ModelInstallPlan {
                id: "whisper-small",
                label: "Whisper Small",
                pros: crate::tr!("多语种识别均衡（约 181MB），适合英文与多语课程"),
                cons: crate::tr!("中文专业术语准确度弱于 SenseVoice/千问，且需要 whisper-cli"),
                source: format!("{base}/{}", crate::whisper::WHISPER_REPO),
                destination: found_dir
                    .clone()
                    .unwrap_or_else(|| root.join("whisper")),
                model_download_bytes: model_bytes,
                runtime_download_bytes: 0,
                total_download_bytes: model_bytes,
                found_dir,
                is_external,
            }
        }
        "whisper-base" => {
            let spec = crate::whisper::model_spec("whisper-base").expect("spec");
            let found = crate::whisper::resolve_model_path(root, &extras, "whisper-base");
            let model_bytes = if found.is_some() { 0 } else { spec.bytes };
            let found_dir = found.as_ref().and_then(|f| f.parent().map(Path::to_path_buf));
            let is_external = found_dir
                .as_ref()
                .is_some_and(|dir| !dir.starts_with(root));
            ModelInstallPlan {
                id: "whisper-base",
                label: "Whisper Base",
                pros: crate::tr!("体积最小（约 57MB），适合极低配置电脑快速试用多语种"),
                cons: crate::tr!("中文专业课术语识别率较低，且需要 whisper-cli"),
                source: format!("{base}/{}", crate::whisper::WHISPER_REPO),
                destination: found_dir
                    .clone()
                    .unwrap_or_else(|| root.join("whisper")),
                model_download_bytes: model_bytes,
                runtime_download_bytes: 0,
                total_download_bytes: model_bytes,
                found_dir,
                is_external,
            }
        }
        _ => {
            let found = resolve_llama_paths(root, &extras);
            let default_files = llama_paths(root);
            let mut model_bytes = 0u64;
            if found.is_none() {
                if !file_complete(&default_files.model) {
                    model_bytes += 1_900_000_000;
                }
                if !file_complete(&default_files.mmproj) {
                    model_bytes += 500_000_000;
                }
            }
            let found_dir = found
                .as_ref()
                .and_then(|f| f.model.parent().map(Path::to_path_buf));
            let is_external = found_dir
                .as_ref()
                .is_some_and(|dir| !dir.starts_with(root));
            ModelInstallPlan {
                id: crate::config::DEFAULT_ASR_MODEL,
                label: "Qwen3 1.7B",
                pros: crate::tr!("中文课程与专业术语准确率最高，已验证稳定"),
                cons: crate::tr!("体积较大（约 2.4GB），需要 llama-server，纯 CPU 较慢，建议配独显"),
                source: format!("{base}/ggml-org/Qwen3-ASR-1.7B-GGUF"),
                destination: found_dir.clone().unwrap_or_else(|| {
                    default_files.model.parent().unwrap().to_path_buf()
                }),
                model_download_bytes: model_bytes,
                runtime_download_bytes: 0,
                total_download_bytes: model_bytes,
                found_dir,
                is_external,
            }
        }
    }
}

fn unsupported_model(status: &status::LocalModelStatus) -> anyhow::Error {
    let available = crate::config::local_models(status.provider)
        .iter()
        .map(|m| m.id)
        .collect::<Vec<_>>()
        .join(", ");
    anyhow::anyhow!(
        "所选识别方式不支持模型「{}」。可用：{available} / The {} backend does not support model \"{}\". Available: {available}",
        status.model,
        status.provider,
        status.model
    )
}

/// 下载缺失的模型文件（不加载）。`verify` 时额外用正式加载器验证 Apple/NPU 模型可离线加载。
enum CoremlMode {
    /// Download/repair files only; the later transcription loads the model.
    Cache,
    /// Load the model as the requested preparation step.
    Prepare {
        #[cfg_attr(
            not(apple_native),
            expect(dead_code, reason = "Used only by the native Apple loader")
        )]
        cached: bool,
    },
}

async fn fetch_model(
    provider: crate::config::AsrProvider,
    model: &str,
    root: &Path,
    coreml: CoremlMode,
) -> Result<()> {
    use crate::config::AsrProvider;
    match provider {
        AsrProvider::Cpu | AsrProvider::Gpu => download_cpu_gpu_model(model, root).await,
        AsrProvider::Coreml => {
            #[cfg(apple_native)]
            {
                let model = model.to_owned();
                tokio::task::spawn_blocking(move || {
                    match coreml {
                        CoremlMode::Cache => crate::apple::prepare_cache(&model)?,
                        CoremlMode::Prepare { cached } => {
                            if !cached {
                                crate::apple::prepare_cache(&model)?;
                            }
                            crate::apple::prepare_model(&model)?;
                        }
                    }
                    Ok(())
                })
                .await
                .context(crate::tr!(
                    "模型准备未完成 / Model preparation did not complete"
                ))?
            }
            #[cfg(not(apple_native))]
            {
                let _ = (model, coreml);
                Err(anyhow::anyhow!(crate::tr!(
                    "此程序未包含 Apple 原生识别运行时 / This build does not include the Apple native transcription runtime"
                )))
            }
        }
        AsrProvider::Npu => {
            let model = crate::npu::resolve_npu_model(Some(model));
            tokio::task::spawn_blocking(move || crate::npu::prepare_npu_model(&model))
                .await
                .context(crate::tr!(
                    "NPU 模型准备未完成 / NPU model preparation did not complete"
                ))?
        }
        AsrProvider::Api => Ok(()),
    }
}

/// Check model readiness and only download when explicitly authorized (`allow_download = true`).
/// Subtitle-only runs never call this function.
pub async fn ensure_cache_authorized(
    provider: crate::config::AsrProvider,
    model: &str,
    root: &Path,
    linked_dirs: &[PathBuf],
    allow_download: bool,
) -> Result<()> {
    let status = status::inspect_with_links(provider, model, root, linked_dirs)?;
    if !status.can_prepare {
        return Err(unsupported_model(&status));
    }
    if matches!(
        status.state,
        status::CacheState::Cached | status::CacheState::Loaded
    ) {
        return Ok(());
    }
    if !allow_download {
        let plan = install_plan(&status.model, root, linked_dirs);
        anyhow::bail!(
            "尚未安装本地识别模型「{}」（需下载约 {} MB），且当前任务未授权自动下载。请先在模型管理中确认下载，或关联已有模型目录，或改用已有字幕/云端服务。 / Local speech model \"{}\" is not installed (~{} MB) and automatic download is not authorized; confirm download in Model Management, link an existing model folder, or use subtitles/cloud ASR.",
            plan.label,
            plan.total_download_bytes / 1_048_576,
            plan.label,
            plan.total_download_bytes / 1_048_576,
        );
    }
    fetch_model(provider, &status.model, root, CoremlMode::Cache).await
}

/// Retrieve missing local model files when explicitly invoked by a preparation flow.
pub async fn ensure_cache(
    provider: crate::config::AsrProvider,
    model: &str,
    root: &Path,
) -> Result<()> {
    ensure_cache_authorized(provider, model, root, &[], true).await
}

/// Prepare the exact selected backend without sending course content or changing settings.
pub async fn prepare(
    provider: crate::config::AsrProvider,
    model: &str,
    root: &Path,
) -> Result<status::LocalModelStatus> {
    use crate::config::AsrProvider;
    let before = status::inspect(provider, model, root)?;
    if !before.can_prepare {
        return Err(unsupported_model(&before));
    }
    crate::progress::stage("model/prepare", "start");
    let cached = matches!(
        before.state,
        status::CacheState::Cached | status::CacheState::Loaded
    );
    let result = fetch_model(
        provider,
        &before.model,
        root,
        CoremlMode::Prepare { cached },
    )
    .await;
    let after = status::inspect(provider, model, root).unwrap_or_else(|error| {
        tracing::warn!("模型二次检查失败，沿用准备前状态 / Post-prepare inspection failed; keeping the pre-prepare status: {error:#}");
        before
    });
    let loaded = result.is_ok() && matches!(provider, AsrProvider::Coreml | AsrProvider::Npu);
    let error = result.as_ref().err().map(|error| format!("{error:#}"));
    if let Err(error) = status::record_result(&after, loaded, error) {
        tracing::warn!(
            "模型检查结果暂时无法保存 / Could not save the model check result: {error:#}"
        );
    }
    result?;
    crate::progress::stage("model/prepare", "done");
    Ok(status::with_receipt(after))
}

const HF_REPO_PATH: &str = "ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/main";

/// llama GGUF 模型 slug：模型目录名与 checkpoint 身份都由它派生。
const LLAMA_MODEL_SLUG: &str = crate::config::DEFAULT_ASR_MODEL;
const LLAMA_MODEL_FILE: &str = "Qwen3-ASR-1.7B-Q8_0.gguf";
const LLAMA_MMPROJ_FILE: &str = "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf";

/// 当前 llama GGUF 模型的身份字符串（checkpoint/日志用），与模型目录同源。
pub fn llama_gguf_identity() -> String {
    format!("{LLAMA_MODEL_SLUG}-gguf")
}

/// Hugging Face 端点：尊重 HF_ENDPOINT 镜像（与 CoreML 路径行为一致）。
fn hf_base(endpoint: Option<String>) -> String {
    endpoint
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://huggingface.co".into())
}

fn current_hf_endpoint() -> Option<String> {
    std::env::var("HF_ENDPOINT").ok()
}

#[derive(Debug, Clone)]
pub struct LlamaAsr {
    pub model: PathBuf,
    pub mmproj: PathBuf,
}

pub fn llama_paths(root: &Path) -> LlamaAsr {
    let d = root.join(format!("llama-{LLAMA_MODEL_SLUG}"));
    LlamaAsr {
        model: d.join(LLAMA_MODEL_FILE),
        mmproj: d.join(LLAMA_MMPROJ_FILE),
    }
}

pub fn llama_ready(root: &Path) -> bool {
    let p = llama_paths(root);
    file_complete(&p.model) && file_complete(&p.mmproj)
}

/// 统一文件完整性校验（最小大小 + 可选文件头魔数 + manifest 精确字节数）。
pub(crate) fn file_complete_with_magic(
    path: &Path,
    min_bytes: u64,
    magics: Option<&[&[u8]]>,
) -> bool {
    let Ok(md) = fs::metadata(path) else {
        return false;
    };
    if !path.is_file() || md.len() < min_bytes {
        return false;
    }
    if let Some(allowed) = magics {
        let max_len = allowed.iter().map(|m| m.len()).max().unwrap_or(0);
        let mut head = vec![0u8; max_len];
        if fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_err()
            || !allowed.iter().any(|m| head.starts_with(m))
        {
            return false;
        }
    }
    let manifest = path.with_extension("manifest.json");
    if let Ok(s) = fs::read_to_string(&manifest)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
        && let Some(expected) = v.get("size").and_then(|s| s.as_u64())
    {
        return md.len() == expected;
    }
    true
}

/// 文件完整性：有 manifest（下载完成时记录的精确字节数）时按字节数校验；
/// 无 manifest 的旧缓存检查合法 GGUF 文件头及最小大小；这不等于模型已加载成功。
fn file_complete(path: &Path) -> bool {
    let Ok(md) = fs::metadata(path) else {
        return false;
    };
    // >1MB 启发式：GGUF 合法文件头（magic + 版本 + 张量元数据索引）加上任何
    // 可用权重都远超 1MB；≤1MB 必是截断残留或代理/镜像返回的错误页面。
    if !path.is_file() || md.len() <= 1_000_000 {
        return false;
    }
    let mut header = [0_u8; 8];
    if fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_err()
        || &header[..4] != b"GGUF"
        || !matches!(u32::from_le_bytes(header[4..].try_into().unwrap()), 2 | 3)
    {
        return false;
    }
    file_complete_with_magic(path, 1_000_001, None)
}

/// 没有模型就下载；下载过程请保持进程运行。
pub async fn ensure_llama_or_download(root: &Path) -> Result<LlamaAsr> {
    if !llama_ready(root) {
        if !crate::progress::is_json() && !crate::progress::is_quiet() {
            crate::eprintln_tr!(
                "正在下载识别模型（约 2.4GB）/ Downloading speech models (~2.4GB): {}",
                root.display()
            );
        }
        download_models(root).await?;
    }
    Ok(llama_paths(root))
}

/// 下载失败的附加提示：未设镜像时提示 HF_ENDPOINT（直连 Hugging Face
/// 不稳定是常见失败原因）；已设镜像则回显当前端点便于排查。
fn mirror_hint() -> String {
    match current_hf_endpoint() {
        Some(ep) => crate::tr!("下载失败：{}", ep),
        None => "下载失败，请检查网络或配置镜像 / Download failed; check your connection or configure a mirror: \
                 HF_ENDPOINT=https://hf-mirror.com"
            .into(),
    }
}

/// 下载指定 Cpu/Gpu 模型（支持 SenseVoice、Qwen3 1.7B、Whisper Small/Base）。
pub async fn download_cpu_gpu_model(model: &str, root: &Path) -> Result<()> {
    match model {
        crate::config::SENSEVOICE_MODEL => download_sensevoice(root).await,
        "whisper-small" | "whisper-base" => download_whisper_model(model, root).await,
        _ => download_models(root).await,
    }
}

/// 下载并校验 SenseVoice 模型，并在本机缺少 sherpa-onnx 运行时时按需安装官方原生运行库。
pub async fn download_sensevoice(root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    let _download_lock = crate::runtime::lock_file(&root.join(".download.lock"))?;
    let files = crate::sherpa::default_model_files(root);
    let base = hf_base(current_hf_endpoint());
    let model_url = format!(
        "{base}/{}/resolve/main/{}",
        crate::sherpa::SENSEVOICE_REPO,
        crate::sherpa::SENSEVOICE_MODEL_FILE
    );
    let tokens_url = format!(
        "{base}/{}/resolve/main/{}",
        crate::sherpa::SENSEVOICE_REPO,
        crate::sherpa::SENSEVOICE_TOKENS_FILE
    );
    let (model_res, tokens_res) = tokio::join!(
        download_file_verified(
            &model_url,
            &files.model,
            crate::sherpa::SENSEVOICE_MODEL_FILE,
            Some(crate::sherpa::SENSEVOICE_MODEL_SHA256),
            crate::sherpa::model_file_complete,
        ),
        download_file_verified(
            &tokens_url,
            &files.tokens,
            crate::sherpa::SENSEVOICE_TOKENS_FILE,
            Some(crate::sherpa::SENSEVOICE_TOKENS_SHA256),
            crate::sherpa::tokens_file_complete,
        ),
    );
    model_res.with_context(mirror_hint)?;
    tokens_res.with_context(mirror_hint)?;

    if !crate::sherpa::runtime_available(root)
        && let Some(asset) = crate::sherpa::platform_runtime_asset()
    {
        install_sherpa_runtime(root, asset).await?;
    }
    anyhow::ensure!(
        crate::sherpa::model_file_complete(&files.model)
            && crate::sherpa::tokens_file_complete(&files.tokens),
        crate::tr!("SenseVoice 模型校验不完整，请重试 / SenseVoice model verification incomplete; please retry")
    );
    Ok(())
}

async fn install_sherpa_runtime(
    root: &Path,
    asset: crate::sherpa::SherpaRuntimeAsset,
) -> Result<()> {
    let runtime_dir = crate::sherpa::managed_runtime_dir(root);
    fs::create_dir_all(&runtime_dir)?;
    let archive_path = runtime_dir.join(asset.filename);
    download_file_verified(
        asset.url,
        &archive_path,
        asset.filename,
        Some(asset.sha256),
        |p| p.is_file() && fs::metadata(p).is_ok_and(|m| m.len() == asset.bytes),
    )
    .await
    .context(crate::tr!(
        "SenseVoice 运行库下载失败，请检查网络后重试 / Failed to download SenseVoice runtime; check network and retry"
    ))?;

    let target = runtime_dir.clone();
    let archive = archive_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut cmd = std::process::Command::new("tar");
        cmd.args(["-xjf"])
            .arg(&archive)
            .arg("-C")
            .arg(&target);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = crate::runtime::run_bounded("tar", &mut cmd, std::time::Duration::from_secs(180))?;
        anyhow::ensure!(
            out.status.success(),
            "解压 SenseVoice 运行库失败：{0} / Failed to extract SenseVoice runtime: {0}",
            crate::error::tail_lines(&out.stderr, 5)
        );
        let _ = fs::remove_file(&archive);
        let _ = fs::remove_file(archive.with_extension("manifest.json"));
        Ok(())
    })
    .await
    .context(crate::tr!("解压运行库任务中断 / Runtime extraction task interrupted"))??;

    anyhow::ensure!(
        crate::sherpa::find_offline_cli(root).is_some(),
        crate::tr!("解压完成但未找到 sherpa-onnx-offline 可执行文件 / Extraction finished but sherpa-onnx-offline was not found")
    );
    Ok(())
}

/// 下载并校验 Whisper GGML 模型（whisper-small / whisper-base）。
pub async fn download_whisper_model(model_id: &str, root: &Path) -> Result<()> {
    let spec = crate::whisper::model_spec(model_id)
        .with_context(|| format!("不支持的 Whisper 模型 / Unsupported Whisper model: {model_id}"))?;
    fs::create_dir_all(root)?;
    let _download_lock = crate::runtime::lock_file(&root.join(".download.lock"))?;
    let dest = crate::whisper::default_model_path(root, model_id).unwrap();
    let base = hf_base(current_hf_endpoint());
    let url = format!(
        "{base}/{}/resolve/main/{}",
        crate::whisper::WHISPER_REPO,
        spec.filename
    );
    download_file_verified(
        &url,
        &dest,
        spec.filename,
        Some(spec.sha256),
        crate::whisper::model_file_complete,
    )
    .await
    .with_context(mirror_hint)?;
    Ok(())
}

/// 下载 llama.cpp Qwen3-ASR GGUF。
pub async fn download_models(root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    let _download_lock = crate::runtime::lock_file(&root.join(".download.lock"))?;
    let p = llama_paths(root);
    let base = hf_base(current_hf_endpoint());
    tracing::info!(endpoint = %base, "huggingface endpoint");
    let model_url = format!("{base}/{HF_REPO_PATH}/{LLAMA_MODEL_FILE}");
    let projector_url = format!("{base}/{HF_REPO_PATH}/{LLAMA_MMPROJ_FILE}");
    let (model, projector) = tokio::join!(
        download_file(&model_url, &p.model, LLAMA_MODEL_FILE),
        download_file(&projector_url, &p.mmproj, LLAMA_MMPROJ_FILE),
    );
    model.with_context(mirror_hint)?;
    projector.with_context(mirror_hint)?;
    anyhow::ensure!(
        llama_ready(root),
        crate::tr!(
            "模型文件下载不完整，请重新运行 course2md models download / Model download incomplete; run course2md models download again"
        )
    );
    tracing::info!(path = %root.display(), "models ready");
    Ok(())
}

/// 下载重试次数（2.4GB 大文件，网络抖动/代理断流常见）。
const DOWNLOAD_ATTEMPTS: usize = 3;

/// 4xx（除 429 限流）是确定性错误（鉴权失败/路径错/镜像缺文件），退避重试无意义。
fn is_permanent_status(code: u16) -> bool {
    code != 429 && (400..500).contains(&code)
}

/// 确定性 HTTP 错误标记：重试循环见此类型直接失败。
#[derive(Debug)]
struct PermanentHttp(String);

impl std::fmt::Display for PermanentHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PermanentHttp {}

async fn download_file(url: &str, dest: &Path, label: &str) -> Result<()> {
    download_file_verified(url, dest, label, None, file_complete).await
}

async fn download_file_verified(
    url: &str,
    dest: &Path,
    label: &str,
    expected_sha256: Option<&str>,
    is_complete: impl Fn(&Path) -> bool,
) -> Result<()> {
    if dest.is_file() && is_complete(dest) {
        tracing::info!(label, "skip existing");
        return Ok(());
    }
    if dest.is_file() {
        // 校验不过的残留文件（截断/损坏）直接移除，避免"发现坏了却重下不了"
        tracing::warn!(
            label,
            "模型文件不完整，正在重新下载 / Model file incomplete; downloading again"
        );
        let _ = fs::remove_file(dest);
        let _ = fs::remove_file(dest.with_extension("manifest.json"));
    }
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p)?;
    }
    let tmp = dest.with_extension("part");
    let url = url.to_string();
    let dest = dest.to_path_buf();
    let label = label.to_string();
    let expected_sha256 = expected_sha256.map(str::to_owned);
    let stage = format!("model/{label}");
    crate::progress::stage(&stage, "start");
    tokio::task::spawn_blocking(move || -> Result<()> {
        // 只设连接/读超时，不设整体超时：大文件下完为止，读超时 10 分钟无数据视为挂起
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(30))
            .timeout_read(std::time::Duration::from_secs(600))
            .build();
        let mut last_err: Option<anyhow::Error> = None;
        for attempt in 1..=DOWNLOAD_ATTEMPTS {
            if attempt > 1 {
                let wait = std::time::Duration::from_secs(1 << (attempt - 1)); // 2s、4s 指数退避
                tracing::warn!(
                    label = %label,
                    attempt,
                    of = DOWNLOAD_ATTEMPTS,
                    ?wait,
                    "下载失败，稍后重试 / Download failed; retrying shortly"
                );
                crate::runtime::interruptible_sleep(wait)?;
            }
            match download_once_verified(&agent, &url, &tmp, &dest, &label, expected_sha256.as_deref()) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    // 确定性 HTTP 错误（4xx≠429）与取消不再重试
                    if e.downcast_ref::<PermanentHttp>().is_some()
                        || crate::dispatch::check_control().is_err()
                    {
                        return Err(e);
                    }
                    // 保留 .part：日志给出断点位置；当前实现重跑会从头下载
                    tracing::warn!(
                        label = %label,
                        part = %tmp.display(),
                        "下载失败，重试将从头下载 / Download failed; retrying starts a fresh download: {e:#}"
                    );
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow::anyhow!(crate::tr!("模型下载失败 / Model download failed"))))
    })
    .await
    .context(crate::tr!("模型下载任务失败 / Model download task failed"))??;
    crate::progress::stage(&stage, "done");
    Ok(())
}

#[cfg(test)]
fn download_once(
    agent: &ureq::Agent,
    url: &str,
    tmp: &Path,
    dest: &Path,
    label: &str,
) -> Result<()> {
    download_once_verified(agent, url, tmp, dest, label, None)
}

/// 单次下载尝试：流式校验 SHA-256（可选），每 1 MiB 检查取消，成功时原子落盘 dest 并写 manifest。
fn download_once_verified(
    agent: &ureq::Agent,
    url: &str,
    tmp: &Path,
    dest: &Path,
    label: &str,
    expected_sha256: Option<&str>,
) -> Result<()> {
    tracing::info!(label = %label, url = %url, "download");
    let resp = match agent.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, resp)) => {
            // 错误信息携带响应体尾部（服务器返回的错误页/JSON 通常是排查关键）
            let body = resp.into_string().unwrap_or_default();
            let n = body.chars().count();
            let tail: String = body.chars().skip(n.saturating_sub(200)).collect();
            let msg = format!("HTTP {code}: {tail}");
            if is_permanent_status(code) {
                return Err(anyhow::anyhow!(PermanentHttp(msg)));
            }
            return Err(anyhow::anyhow!(
                "模型请求失败 / Model request failed: {msg}"
            ));
        }
        Err(e) => {
            return Err(
                anyhow::Error::new(e).context(crate::tr!("模型请求失败 / Model request failed"))
            );
        }
    };
    let total: u64 = resp
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let pb = crate::progress::Bar::new(format!("model/{label}"), total)
        .with_template("{spinner:.green} {msg} [{bar:32.cyan/blue}] {bytes}/{total_bytes} ({eta})");
    pb.set_message(label.to_string());
    let mut reader = resp.into_reader();
    let mut out = fs::File::create(tmp)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 256];
    let mut done: u64 = 0;
    let mut since_check: u64 = 0;
    loop {
        // 每 1MB 检查一次取消，桌面端取消模型下载时快速响应
        if since_check >= 1 << 20 {
            crate::dispatch::check_control()?;
            since_check = 0;
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut out, &buf[..n])?;
        hasher.update(&buf[..n]);
        done += n as u64;
        since_check += n as u64;
        pb.set_position(done);
    }
    out.sync_all()?;
    drop(out);
    if total > 0 && done != total {
        pb.finish();
        anyhow::bail!(
            "下载不完整，请重试 / Incomplete download; retry (expected {total} bytes, received {done})"
        );
    }
    let actual_sha = format!("{:x}", hasher.finalize());
    if let Some(expected) = expected_sha256
        && !actual_sha.eq_ignore_ascii_case(expected)
    {
        pb.finish();
        let _ = fs::remove_file(tmp);
        anyhow::bail!(
            "文件校验失败（SHA-256 不一致），已丢弃不完整文件，请重试 / Checksum mismatch; discarded downloaded file, please retry (expected {expected}, got {actual_sha})"
        );
    }
    fs::rename(tmp, dest)?;
    if let Err(error) = crate::checkpoint::atomic_write(
        &dest.with_extension("manifest.json"),
        serde_json::json!({
            "size": if total > 0 { total } else { done },
            "sha256": actual_sha,
        })
        .to_string()
        .as_bytes(),
    ) {
        tracing::warn!(path = %dest.display(), "模型清单未能写入 / Could not write the model manifest: {error:#}");
    }
    pb.finish();
    tracing::info!(label = %label, bytes = done, sha256 = %actual_sha, "downloaded");
    Ok(())
}

pub fn list_models(root: &Path) {
    let p = llama_paths(root);
    println!(
        "gpu/cpu 模型目录 / gpu/cpu model directory: {}",
        root.display()
    );
    println!(
        "  model  {} {}",
        if file_complete(&p.model) {
            crate::tr!("就绪 / Ready")
        } else {
            crate::tr!("缺失或不完整 / Missing or incomplete")
        },
        p.model.display()
    );
    println!(
        "  mmproj {} {}",
        if file_complete(&p.mmproj) {
            crate::tr!("就绪 / Ready")
        } else {
            crate::tr!("缺失或不完整 / Missing or incomplete")
        },
        p.mmproj.display()
    );
    if !llama_ready(root) {
        println!(
            "下载或修复 / Download or repair: course2md models download --dir \"{}\"",
            root.display()
        );
    }
    crate::println_tr!(
        "Apple 和 NPU 模型由各自后端管理 / Apple and NPU models are managed by their backends."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_and_unknown_size_downloads_only_publish_complete_files() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for response in [
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabcdef",
                "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n12345",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read(&mut byte).unwrap() == 0 {
                        break;
                    }
                    request.push(byte[0]);
                }
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        let root = tempfile::tempdir().unwrap();
        let temporary = root.path().join("model.part");
        let destination = root.path().join("model.bin");
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(3))
            .build();
        let url = format!("http://{address}/model");
        assert!(download_once(&agent, &url, &temporary, &destination, "synthetic").is_err());
        assert!(!destination.exists());
        assert_eq!(fs::read(&temporary).unwrap(), b"abc");
        download_once(&agent, &url, &temporary, &destination, "synthetic").unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"abcdef");
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(destination.with_extension("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["size"], 6);
        assert!(!temporary.exists());
        let known = root.path().join("known.bin");
        download_once(&agent, &url, &temporary, &known, "synthetic").unwrap();
        assert_eq!(fs::read(&known).unwrap(), b"12345");
        server.join().unwrap();
        let missing = root.path().join("offline.bin");
        assert!(download_once(&agent, &url, &temporary, &missing, "synthetic").is_err());
        assert!(!missing.exists());
        assert_eq!(fs::read(destination).unwrap(), b"abcdef");
    }

    #[test]
    fn hf_endpoint_mirror_is_honored() {
        assert_eq!(hf_base(None), "https://huggingface.co");
        assert_eq!(
            hf_base(Some("https://hf-mirror.com".into())),
            "https://hf-mirror.com"
        );
        // 尾部斜杠归一；空白视为未设置
        assert_eq!(
            hf_base(Some("https://hf-mirror.com/".into())),
            "https://hf-mirror.com"
        );
        assert_eq!(hf_base(Some("  ".into())), "https://huggingface.co");
    }

    #[test]
    fn unauthorized_missing_model_never_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt
            .block_on(ensure_cache_authorized(
                crate::config::AsrProvider::Cpu,
                crate::config::SENSEVOICE_MODEL,
                dir.path(),
                &[],
                false,
            ))
            .unwrap_err();
        assert!(
            err.to_string().contains("未授权") || err.to_string().contains("not authorized"),
            "unexpected error: {err:#}"
        );
        assert!(!dir.path().join("sensevoice").exists());
    }

    #[test]
    fn recommendation_prefers_existing_qwen_else_sensevoice() {
        let dir = tempfile::tempdir().unwrap();
        // 空目录（无千问）→ 推荐 SenseVoice（注意隔离系统目录：只测试纯新目录逻辑）
        let plan = install_plan(crate::config::SENSEVOICE_MODEL, dir.path(), &[]);
        assert_eq!(plan.id, crate::config::SENSEVOICE_MODEL);
        assert!(plan.model_download_bytes > 0);
        assert!(!plan.pros.is_empty() && !plan.cons.is_empty());

        // 若目标目录或外部关联目录已有合法千问 GGUF → 优先复用千问
        let ext = tempfile::tempdir().unwrap();
        let qwen_dir = ext.path().join("llama-qwen3-1.7b");
        fs::create_dir_all(&qwen_dir).unwrap();
        let mut fake_gguf = vec![0u8; 1_000_010];
        fake_gguf[..4].copy_from_slice(b"GGUF");
        fake_gguf[4..8].copy_from_slice(&3u32.to_le_bytes());
        fs::write(qwen_dir.join(LLAMA_MODEL_FILE), &fake_gguf).unwrap();
        fs::write(qwen_dir.join(LLAMA_MMPROJ_FILE), &fake_gguf).unwrap();
        let (rec, reused) = recommend_local_model(dir.path(), &[ext.path().to_path_buf()]);
        assert_eq!(rec, crate::config::DEFAULT_ASR_MODEL);
        assert!(reused);
        let qwen_plan = install_plan(
            crate::config::DEFAULT_ASR_MODEL,
            dir.path(),
            &[ext.path().to_path_buf()],
        );
        assert_eq!(qwen_plan.model_download_bytes, 0);
        assert!(qwen_plan.is_external);
    }

    #[test]
    fn checksum_mismatch_discards_download_and_never_publishes() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            while !req.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                if stream.read(&mut b).unwrap() == 0 {
                    break;
                }
                req.push(b[0]);
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
                .unwrap();
        });
        let root = tempfile::tempdir().unwrap();
        let tmp = root.path().join("m.part");
        let dest = root.path().join("m.bin");
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(3))
            .build();
        let err = download_once_verified(
            &agent,
            &format!("http://{address}/m"),
            &tmp,
            &dest,
            "m",
            Some("0000000000000000000000000000000000000000000000000000000000000000"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("SHA-256") || err.to_string().contains("Checksum"));
        assert!(!dest.exists());
        assert!(!tmp.exists());
        server.join().unwrap();
    }

    #[test]
    fn permanent_status_classification() {
        // 确定性错误：不重试
        for code in [400, 401, 403, 404, 422] {
            assert!(is_permanent_status(code), "{code} 应直接失败");
        }
        // 429 限流与 5xx 服务端错误：值得退避重试
        for code in [429, 500, 502, 503] {
            assert!(!is_permanent_status(code), "{code} 应重试");
        }
    }
}
