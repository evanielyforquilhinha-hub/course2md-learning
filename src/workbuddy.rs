//! WorkBuddy's supported CLI transport. No login tokens are copied or inspected.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const ADDRESS: &str = "workbuddy://local";
const LIMIT: u64 = 16 * 1024 * 1024;
static REQUEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn message() -> &'static str {
    crate::tr!(
        "WorkBuddy 请求未完成；请检查登录、模型与额度，确认原请求后再重试 / WorkBuddy request did not complete; check login, model and credits before retrying"
    )
}

fn runtime() -> Result<(PathBuf, PathBuf, PathBuf)> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .context("WorkBuddy home is unavailable")?;
    let cli = if let Some(path) = std::env::var_os("COURSE2MD_WORKBUDDY_CLI") {
        PathBuf::from(path)
    } else {
        let suffix = "Programs/WorkBuddy/resources/app.asar.unpacked/cli/bin/codebuddy";
        let candidates = [
            home.join("AppData/Local").join(suffix),
            PathBuf::from(
                "C:/Program Files/WorkBuddy/resources/app.asar.unpacked/cli/bin/codebuddy",
            ),
            PathBuf::from(
                "/Applications/WorkBuddy.app/Contents/Resources/app.asar.unpacked/cli/bin/codebuddy",
            ),
        ];
        candidates.into_iter().find(|path| path.is_file()).context(crate::tr!(
            "未找到 WorkBuddy CLI，请先安装并登录 WorkBuddy / WorkBuddy CLI was not found; install and sign in to WorkBuddy"))?
    };
    ensure!(cli.is_file(), "WorkBuddy CLI path is unavailable");
    let node = std::env::var_os("COURSE2MD_WORKBUDDY_NODE").map(PathBuf::from)
        .or_else(|| which::which("node").ok()).context(crate::tr!(
            "未找到 Node.js，请安装 Node.js 后重试 / Node.js was not found; install Node.js and retry"))?;
    ensure!(node.is_file(), "Node.js path is unavailable");
    Ok((node, cli, home.join(".workbuddy")))
}

fn input(messages: &[Value], session: &str) -> Result<Value> {
    ensure!(!messages.is_empty(), "Empty WorkBuddy request");
    let mut content = Vec::new();
    for message in messages {
        let role = message["role"].as_str().context("Missing message role")?;
        ensure!(
            matches!(role, "system" | "developer" | "user" | "assistant"),
            "Invalid message role"
        );
        content.push(json!({"type":"text", "text":format!("[{}]\n",role)}));
        match &message["content"] {
            Value::String(text) => content.push(json!({"type":"text","text":text})),
            Value::Array(parts) => {
                for part in parts {
                    match part["type"].as_str() {
                    Some("text") => content.push(json!({"type":"text","text":part["text"].as_str().context("Missing text")?})),
                    Some("image_url") => {
                        ensure!(role=="user", "Images require user role");
                        let uri=part["image_url"]["url"].as_str().context("Missing image")?;
                        let (prefix,data)=uri.split_once(",").context("Image must be inline")?;
                        let mime=prefix.strip_prefix("data:").and_then(|p|p.strip_suffix(";base64")).context("Image must be base64")?;
                        ensure!(matches!(mime,"image/png"|"image/jpeg"|"image/webp"|"image/gif"),"Unsupported image type");
                        use base64::Engine as _;
                        ensure!(!data.is_empty() && base64::engine::general_purpose::STANDARD.decode(data).is_ok(), "Invalid image encoding");
                        content.push(json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}}));
                    }
                    _ => bail!("Unsupported WorkBuddy content"),
                }
                }
            }
            _ => bail!("Invalid WorkBuddy message"),
        }
    }
    Ok(json!({"type":"user","session_id":session,"message":{"role":"user","content":content}}))
}

fn normalize(raw: &[u8], session: &str) -> Result<Value> {
    let value: Value = serde_json::from_slice(raw).context(message())?;
    let events: Vec<&Value> = match &value {
        Value::Array(v) => v.iter().collect(),
        _ => vec![&value],
    };
    ensure!(
        !events.iter().any(
            |e| e.pointer("/message/stop_reason").and_then(Value::as_str) == Some("max_tokens")
        ),
        "{}",
        message()
    );
    let result = events
        .iter()
        .rev()
        .find(|e| e["type"] == "result")
        .context(message())?;
    ensure!(
        result["subtype"] == "success"
            && result["is_error"] == false
            && result["session_id"] == session,
        "{}",
        message()
    );
    let text = result["result"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .context(message())?;
    let mut response = json!({"id":session,"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":text}}]});
    if let Some(model) = result.get("model").and_then(Value::as_str) {
        response["model"] = model.into();
    }
    if let Some(usage) = result.get("usage")
        && let (Some(i), Some(o)) = (
            usage["input_tokens"].as_u64(),
            usage["output_tokens"].as_u64(),
        )
    {
        response["usage"] = json!({"prompt_tokens":i,"completion_tokens":o,"total_tokens":i+o});
    }
    Ok(response)
}

/// CLI-advertised candidates only; a capability check still validates account access.
pub fn models(cancelled: &AtomicBool) -> Result<Vec<String>> {
    let (node, cli, home) = runtime()?;
    let directory = tempfile::tempdir()?;
    let mut command = Command::new(node);
    command
        .arg(cli)
        .arg("--help")
        .args([
            "--setting-sources",
            "user",
            "--settings",
            "{\"disableAllHooks\":true}",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            "{\"mcpServers\":{}}",
        ])
        .env("CODEBUDDY_CONFIG_DIR", home)
        .env("CODEBUDDY_DISABLE_COMPILE_CACHE", "1")
        .env("CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS", "1")
        .current_dir(directory.path());
    let text = String::from_utf8(execute(command, None, Duration::from_secs(12), cancelled)?)?;
    let line = text
        .lines()
        .find(|l| l.contains("Currently supported:"))
        .context("WorkBuddy model candidates are unavailable")?;
    let list = line
        .split("Currently supported:")
        .nth(1)
        .unwrap_or_default()
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')');
    let models: Vec<String> = list
        .split(',')
        .map(str::trim)
        .filter(|id| valid_model(id))
        .map(str::to_owned)
        .collect();
    ensure!(
        !models.is_empty(),
        "WorkBuddy model candidates are unavailable"
    );
    Ok(models)
}

fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

pub fn request(model: &str, messages: &[Value], cancelled: &AtomicBool) -> Result<Value> {
    ensure!(valid_model(model), "Invalid WorkBuddy model ID");
    let deadline = Instant::now() + Duration::from_secs(300);
    let _request = loop {
        ensure!(
            !cancelled.load(Ordering::Acquire) && Instant::now() < deadline,
            "{}",
            message()
        );
        match REQUEST_LOCK.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(_)) => bail!("{}", message()),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(50))
            }
        }
    };
    let (node, cli, home) = runtime()?;
    let session = format!("course-{}", crate::random_b64url(24)?);
    let payload = serde_json::to_vec(&input(messages, &session)?)?;
    let dir = tempfile::tempdir()?;
    let mut command = Command::new(node);
    command
        .arg(cli)
        .args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "json",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            "{\"mcpServers\":{}}",
            "--setting-sources",
            "user",
            "--settings",
            "{\"disableAllHooks\":true}",
            "--permission-mode",
            "default",
            "--model",
            model,
            "--effort",
            "medium",
            "--max-turns",
            "2",
            "--session-id",
            &session,
        ])
        .current_dir(dir.path())
        .env("CODEBUDDY_CONFIG_DIR", home)
        .env("CODEBUDDY_DISABLE_COMPILE_CACHE", "1")
        .env("CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS", "1");
    for name in [
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_BASE_URL",
        "CODEBUDDY_API_KEY",
        "CODEBUDDY_BASE_URL",
        "OPENAI_API_KEY",
        "OPENAI_BASE_URL",
    ] {
        command.env_remove(name);
    }
    let raw = execute(command, Some(payload), Duration::from_secs(300), cancelled)?;
    normalize(&raw, &session)
}

fn execute(
    mut command: Command,
    payload: Option<Vec<u8>>,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>> {
    let output = tempfile::tempfile()?;
    let errors = tempfile::tempfile()?;
    let mut stdin = tempfile::tempfile()?;
    use std::io::{Seek, SeekFrom};
    if let Some(payload) = payload {
        stdin.write_all(&payload)?;
        stdin.write_all(b"\n")?;
    }
    stdin.seek(SeekFrom::Start(0))?;
    command
        .stdin(Stdio::from(stdin))
        .stdout(Stdio::from(output.try_clone()?))
        .stderr(Stdio::from(errors.try_clone()?));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    ensure!(
        !cancelled.load(Ordering::Acquire),
        "WorkBuddy request cancelled"
    );
    let mut child = command.spawn().context(message())?;
    let _job = match own_process(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let deadline = Instant::now() + timeout;
    loop {
        if cancelled.load(Ordering::Acquire)
            || Instant::now() >= deadline
            || output.metadata()?.len() > LIMIT
            || errors.metadata()?.len() > LIMIT
        {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{}", message());
        }
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "{}", message());
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut raw = Vec::new();
    let mut output = output;
    output.seek(SeekFrom::Start(0))?;
    output.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "{}", message());
    Ok(raw)
}

pub use process_job::Job as ProcessTree;
/// Keep the handle alive for exactly the lifetime of this invocation.
pub fn own_process(child: &std::process::Child) -> Result<ProcessTree> {
    process_job::own(child)
}

#[cfg(windows)]
mod process_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    type Handle = *mut c_void;
    #[repr(C)]
    struct Basic {
        process_time: i64,
        job_time: i64,
        flags: u32,
        min: usize,
        max: usize,
        count: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }
    #[repr(C)]
    struct Counters {
        a: u64,
        b: u64,
        c: u64,
        d: u64,
        e: u64,
        f: u64,
    }
    #[repr(C)]
    struct Extended {
        basic: Basic,
        io: Counters,
        process_mem: usize,
        job_mem: usize,
        peak_process: usize,
        peak_job: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: Handle, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: u32, info: *const c_void, size: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    pub struct Job(Handle);
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    pub fn own(child: &std::process::Child) -> anyhow::Result<Job> {
        // A non-inherited handle kills only our child tree if this engine is cancelled.
        let handle = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
        anyhow::ensure!(!handle.is_null(), "Cannot isolate WorkBuddy process");
        let job = Job(handle);
        let mut limits: Extended = unsafe { std::mem::zeroed() };
        limits.basic.flags = 0x2000;
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                9,
                &limits as *const _ as *const c_void,
                std::mem::size_of::<Extended>() as u32,
            )
        };
        anyhow::ensure!(ok != 0, "Cannot isolate WorkBuddy process");
        anyhow::ensure!(
            unsafe { AssignProcessToJobObject(handle, child.as_raw_handle()) } != 0,
            "Cannot isolate WorkBuddy process"
        );
        Ok(job)
    }
}
#[cfg(not(windows))]
mod process_job {
    pub struct Job;
    pub fn own(_: &std::process::Child) -> anyhow::Result<Job> {
        Ok(Job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the user's installed WorkBuddy CLI; no model request"]
    fn installed_cli_exposes_model_candidates() {
        let candidates = models(&AtomicBool::new(false)).unwrap();
        assert!(candidates.iter().any(|model| model == "auto"));
        assert!(candidates.len() > 1);
        assert!(candidates.iter().all(|model| valid_model(model)));
    }
    #[test]
    fn images_and_review_history_survive_stdin_conversion() {
        let value=input(&[json!({"role":"system","content":"teach"}),json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,AQ=="}}]}),json!({"role":"assistant","content":"draft"}),json!({"role":"user","content":"review"})],"s").unwrap();
        let parts = value["message"]["content"].as_array().unwrap();
        assert!(
            parts
                .iter()
                .any(|p| p["type"] == "image" && p["source"]["data"] == "AQ==")
        );
        assert!(parts.iter().any(|p| p["text"] == "draft"));
        assert!(input(&[json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"https://example.test/private.png"}}]})],"s").is_err());
    }
    #[test]
    fn only_complete_matching_results_can_be_published() {
        let success = json!([{"type":"result","subtype":"success","is_error":false,"session_id":"s","result":"{\"title\":\"lesson\"}"}]);
        assert_eq!(
            normalize(&serde_json::to_vec(&success).unwrap(), "s").unwrap()["choices"][0]["finish_reason"],
            "stop"
        );
        assert!(normalize(&serde_json::to_vec(&success).unwrap(), "other").is_err());
        for invalid in [
            json!({"type":"result","subtype":"error_max_turns","is_error":true,"session_id":"s","result":"partial"}),
            json!({"type":"result","subtype":"success","is_error":false,"session_id":"s","result":""}),
        ] {
            assert!(normalize(&serde_json::to_vec(&invalid).unwrap(), "s").is_err());
        }
    }
}
