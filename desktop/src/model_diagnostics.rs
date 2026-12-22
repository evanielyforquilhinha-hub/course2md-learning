//! Model evidence is loaded in the background; preparation uses the existing model job.
use super::{settings_detail_group, settings_detail_row, settings_status_row, settings_value};
use crate::theme::*;
use crate::*;
use course2md::{
    config::{AsrProvider, canonical_model, model_dir_from, model_label},
    models::status::{CacheState, LocalModelStatus},
};
use gpui_component::button::*;
use std::path::Path;

/// One vocabulary for cache states across settings, setup and diagnostics.
pub(crate) fn cache_state_label(state: CacheState) -> (BadgeKind, &'static str) {
    match state {
        CacheState::Loaded => (BadgeKind::Success, course2md::tr!("已就绪")),
        CacheState::Cached => (BadgeKind::Success, course2md::tr!("已下载")),
        CacheState::Partial => (BadgeKind::Warning, course2md::tr!("未下载完整")),
        CacheState::Missing => (BadgeKind::Neutral, course2md::tr!("未下载")),
        CacheState::Unsupported => (BadgeKind::Warning, course2md::tr!("不支持")),
    }
}

fn model_status_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl IntoElement,
    divider: bool,
) -> Div {
    settings_status_row(id, label, value)
        .min_h(px(56.))
        .when(divider, |row| {
            row.border_b_1().border_color(color(HAIRLINE))
        })
}

/// Shown wherever a model cannot be prepared while another job runs.
pub(crate) fn job_busy() -> &'static str {
    course2md::tr!("当前任务完成后才能准备模型")
}

/// Preparation log lines shown when expanded; older lines stay in the task log.
const LOG_TAIL: usize = 80;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) provider: AsrProvider,
    pub(crate) model: String,
    pub(crate) root: PathBuf,
    pub(crate) linked_dirs: Vec<PathBuf>,
}
impl Request {
    /// Aliases share the canonical cache entry; an unsupported value is checked as typed.
    pub(crate) fn new(provider: AsrProvider, model: Option<&str>, root: &Path) -> Self {
        Self::with_links(provider, model, root, Vec::new())
    }
    pub(crate) fn with_links(
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
        linked_dirs: Vec<PathBuf>,
    ) -> Self {
        let model = model
            .filter(|model| !model.trim().is_empty())
            .unwrap_or(course2md::config::DEFAULT_ASR_MODEL);
        Self {
            provider,
            model: canonical_model(provider, model).unwrap_or_else(|_| model.to_owned()),
            root: root.into(),
            linked_dirs,
        }
    }
    pub(crate) fn key(&self) -> String {
        let links = self
            .linked_dirs
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("|");
        format!(
            "{}:{}:{}:{}",
            self.provider.as_str(),
            self.model,
            self.root.display(),
            links
        )
    }
}
struct Entry {
    request: Request,
    generation: u64,
    checking: bool,
    result: Option<Result<LocalModelStatus, String>>,
    cache_directories: std::collections::BTreeSet<PathBuf>,
}
impl Entry {
    fn result(&self) -> Option<&Result<LocalModelStatus, String>> {
        self.result.as_ref()
    }
    fn checking(&self) -> bool {
        self.checking
    }
}
/// How the last preparation ended, kept with the request it belongs to.
struct Outcome {
    key: String,
    message: String,
    error: bool,
    cancelled: bool,
}
#[derive(Default)]
pub(super) struct State {
    entries: BTreeMap<String, Entry>,
    /// The request the running model job is preparing; taken when it exits.
    preparing: Option<Request>,
    outcome: Option<Outcome>,
    details: bool,
    cache_details: std::collections::BTreeSet<String>,
}

/// A read-only view for setup. Checks and downloads keep the same ownership as Settings.
pub(crate) struct ModelSetupSnapshot {
    pub(crate) checking: bool,
    pub(crate) result: Option<Result<LocalModelStatus, String>>,
    pub(crate) device_issue: Option<String>,
    pub(crate) preparing: bool,
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) cancelled: bool,
}
fn provider_name(provider: AsrProvider) -> &'static str {
    crate::provider_label(Some(provider))
}

/// Local recognition engines in display order.
pub(crate) const LOCAL_ENGINES: [AsrProvider; 4] = [
    AsrProvider::Coreml,
    AsrProvider::Gpu,
    AsrProvider::Cpu,
    AsrProvider::Npu,
];

/// Choice id of an engine; automatic selection is the empty id.
pub(crate) fn engine_id(provider: Option<AsrProvider>) -> &'static str {
    provider.map_or("", |provider| provider.as_str())
}
pub(crate) fn engine_from_id(id: &str) -> Option<AsrProvider> {
    LOCAL_ENGINES
        .into_iter()
        .find(|provider| provider.as_str() == id)
}
pub(crate) fn engine_icon(provider: Option<AsrProvider>) -> Icon {
    match provider {
        None => icons::auto_fix(),
        Some(AsrProvider::Coreml) => icons::computer(),
        Some(AsrProvider::Gpu) => icons::grid_view(),
        Some(AsrProvider::Cpu) => icons::storage(),
        Some(AsrProvider::Npu) => icons::sparkles(),
        Some(AsrProvider::Api) => icons::cloud(),
    }
}
/// Hardware this platform cannot have is not offered: Apple silicon engines only on
/// macOS, Intel NPU never there. A saved choice stays visible on any platform.
pub(crate) fn engine_offered(provider: AsrProvider, selected: Option<AsrProvider>) -> bool {
    Some(provider) == selected
        || match provider {
            AsrProvider::Coreml => cfg!(target_os = "macos"),
            AsrProvider::Npu => !cfg!(target_os = "macos"),
            _ => true,
        }
}
/// The one compatibility rule for a saved local model, aliases and NPU repositories included.
pub(crate) fn model_supported(provider: AsrProvider, model: &str) -> bool {
    provider != AsrProvider::Api && canonical_model(provider, model).is_ok()
}
pub(crate) fn unsupported_model() -> &'static str {
    course2md::tr!("所选识别方式不支持这个模型，请换一个")
}

/// 模型准备按钮文案的唯一权威来源（设置页与引导页共用）。
pub(crate) fn model_action_label(
    provider: AsrProvider,
    state: Option<&CacheState>,
) -> &'static str {
    match state {
        Some(CacheState::Missing) => course2md::tr!("确认下载模型"),
        Some(CacheState::Partial) => course2md::tr!("继续下载并校验"),
        Some(CacheState::Loaded) => course2md::tr!("重新检查是否可用"),
        Some(CacheState::Cached) if matches!(provider, AsrProvider::Cpu | AsrProvider::Gpu) => {
            course2md::tr!("检查模型文件")
        }
        Some(CacheState::Cached) => course2md::tr!("检查模型是否可用"),
        _ => course2md::tr!("继续准备模型"),
    }
}
/// The one classification of why a local engine cannot run here. Messages,
/// repair actions and engine choices all derive from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeviceIssue {
    Engine,
    AppleHardware,
    AppleRuntime,
    LlamaMissing,
    WhisperMissing,
    SherpaMissing,
    GpuAbsent,
    NpuDevice,
    NpuRuntime,
}
impl DeviceIssue {
    /// A short status for an engine choice.
    pub(crate) fn short(self) -> &'static str {
        match self {
            Self::Engine => course2md::tr!("需要重新安装应用"),
            Self::AppleHardware => course2md::tr!("需要 Apple 芯片的 Mac"),
            Self::GpuAbsent => course2md::tr!("未检测到可用显卡"),
            Self::NpuDevice => course2md::tr!("未检测到 Intel NPU"),
            Self::AppleRuntime
            | Self::LlamaMissing
            | Self::WhisperMissing
            | Self::SherpaMissing
            | Self::NpuRuntime => course2md::tr!("需要安装识别组件"),
        }
    }
    /// The full explanation shown with repair actions.
    fn message(self) -> &'static str {
        match self {
            Self::Engine => course2md::tr!("转换程序无法运行，请重新安装应用"),
            Self::AppleHardware => course2md::tr!("当前系统不支持 Apple 芯片识别，请改用其他方式"),
            Self::AppleRuntime => {
                course2md::tr!("缺少 Apple 识别组件，请重新安装应用或改用其他方式")
            }
            Self::LlamaMissing => {
                course2md::tr!("Qwen3 模型需要 llama-server，可安装 llama.cpp 或改用 SenseVoice")
            }
            Self::WhisperMissing => {
                course2md::tr!("Whisper 模型需要 whisper-cli，可安装 whisper.cpp 或改用 SenseVoice")
            }
            Self::SherpaMissing => {
                course2md::tr!("缺少 SenseVoice 运行组件（sherpa-onnx），请确认下载或改用其他方式")
            }
            Self::GpuAbsent => course2md::tr!("未检测到可用显卡，可改用 CPU"),
            Self::NpuDevice => course2md::tr!("未检测到 Intel NPU，请改用其他方式"),
            Self::NpuRuntime => course2md::tr!("Intel NPU 识别需要 Python（uv），安装后重新检查"),
        }
    }
}
pub(crate) fn device_issue(
    provider: AsrProvider,
    environment: &crate::backend::Environment,
) -> Option<DeviceIssue> {
    device_issue_for_model(provider, None, environment)
}
pub(crate) fn device_issue_for_model(
    provider: AsrProvider,
    model: Option<&str>,
    environment: &crate::backend::Environment,
) -> Option<DeviceIssue> {
    if !environment.engine {
        return Some(DeviceIssue::Engine);
    }
    match provider {
        AsrProvider::Coreml if !cfg!(all(target_os = "macos", target_arch = "aarch64")) => {
            Some(DeviceIssue::AppleHardware)
        }
        AsrProvider::Coreml if !environment.apple => Some(DeviceIssue::AppleRuntime),
        AsrProvider::Gpu => {
            let model = model.unwrap_or(course2md::config::DEFAULT_ASR_MODEL);
            match course2md::config::model_engine(provider, model) {
                course2md::config::LocalEngine::SherpaOnnx => {
                    if !environment.sherpa && course2md::sherpa::platform_runtime_asset().is_none()
                    {
                        Some(DeviceIssue::SherpaMissing)
                    } else {
                        None
                    }
                }
                course2md::config::LocalEngine::WhisperCpp => {
                    (!environment.whisper).then_some(DeviceIssue::WhisperMissing)
                }
                _ => {
                    if !environment.llama {
                        Some(DeviceIssue::LlamaMissing)
                    } else if environment.gpu.is_none() {
                        Some(DeviceIssue::GpuAbsent)
                    } else {
                        None
                    }
                }
            }
        }
        AsrProvider::Cpu => {
            let model = model.unwrap_or(course2md::config::SENSEVOICE_MODEL);
            match course2md::config::model_engine(provider, model) {
                course2md::config::LocalEngine::SherpaOnnx => {
                    if !environment.sherpa && course2md::sherpa::platform_runtime_asset().is_none()
                    {
                        Some(DeviceIssue::SherpaMissing)
                    } else {
                        None
                    }
                }
                course2md::config::LocalEngine::WhisperCpp => {
                    (!environment.whisper).then_some(DeviceIssue::WhisperMissing)
                }
                _ => (!environment.llama).then_some(DeviceIssue::LlamaMissing),
            }
        }
        AsrProvider::Npu if !environment.npu_device => Some(DeviceIssue::NpuDevice),
        AsrProvider::Npu if !environment.npu_runtime => Some(DeviceIssue::NpuRuntime),
        _ => None,
    }
}
/// 仅当环境探测已明确确认存在 `llama-server` 时，才复用已有 Qwen3 1.7B 缓存；
/// 在环境尚未探测完成（`None`）或缺少 `llama-server`（`Some(false)`）时，一律默认推荐轻量的 SenseVoice。
pub(crate) fn choose_recommended_local_model(
    detected_model: &'static str,
    reused_qwen: bool,
    llama_ready: Option<bool>,
) -> &'static str {
    if reused_qwen && llama_ready == Some(true) {
        detected_model
    } else {
        course2md::config::RECOMMENDED_NEW_LOCAL_MODEL
    }
}

impl Desktop {
    pub(crate) fn linked_model_dirs(&self) -> Vec<PathBuf> {
        self.preferences
            .generation()
            .options
            .linked_model_dirs
            .clone()
    }

    pub(crate) fn recommended_local_model(&self) -> &'static str {
        let defaults = &self.preferences.generation().options;
        let root = model_dir_from(defaults.model_dir.as_deref());
        let (model, reused_qwen) =
            course2md::models::recommend_local_model(&root, &defaults.linked_model_dirs);
        choose_recommended_local_model(
            model,
            reused_qwen,
            self.environment.as_ref().map(|env| env.llama),
        )
    }

    pub(crate) fn setup_model_snapshot(
        &self,
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
    ) -> ModelSetupSnapshot {
        let linked = self.linked_model_dirs();
        let req = Request::with_links(provider, model, root, linked);
        let key = req.key();
        let state = &self.settings_ui.model_diagnostics;
        let entry = state.entries.get(&key);
        let outcome = state.outcome.as_ref().filter(|outcome| outcome.key == key);
        ModelSetupSnapshot {
            checking: entry.is_none_or(Entry::checking),
            result: entry.and_then(|entry| entry.result.clone()),
            device_issue: self.model_device_issue_for(provider, Some(&req.model)),
            preparing: self.is_preparing(&key),
            notice: outcome.map(|outcome| (outcome.message.clone(), outcome.error)),
            cancelled: outcome.is_some_and(|outcome| outcome.cancelled),
        }
    }

    /// The request a running model job is preparing.
    fn active_preparation(&self) -> Option<&Request> {
        (self.kind == Kind::Models && self.job.is_some())
            .then_some(self.settings_ui.model_diagnostics.preparing.as_ref())
            .flatten()
    }
    fn is_preparing(&self, key: &str) -> bool {
        self.active_preparation()
            .is_some_and(|active| active.key() == key)
    }

    pub(crate) fn prepare_setup_model(
        &mut self,
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
        cx: &mut Context<Self>,
    ) {
        let linked = self.linked_model_dirs();
        self.begin_model_preparation(Request::with_links(provider, model, root, linked), cx);
    }

    fn default_model_request(&self) -> Request {
        let defaults = &self.preferences.generation().options;
        let provider = defaults
            .provider
            .unwrap_or_else(|| self.recommended_local_provider());
        let model = defaults
            .asr_model
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| {
                if matches!(provider, AsrProvider::Cpu | AsrProvider::Gpu) {
                    self.recommended_local_model()
                } else {
                    course2md::config::DEFAULT_ASR_MODEL
                }
            });
        Request::with_links(
            provider,
            Some(model),
            &model_dir_from(defaults.model_dir.as_deref()),
            defaults.linked_model_dirs.clone(),
        )
    }
    pub fn ensure_model_diagnostic(
        &mut self,
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
        cx: &mut Context<Self>,
    ) {
        let linked = self.linked_model_dirs();
        let request = Request::with_links(provider, model, root, linked);
        if request.provider == AsrProvider::Api {
            return;
        }
        if self
            .settings_ui
            .model_diagnostics
            .entries
            .contains_key(&request.key())
        {
            return;
        }
        self.check_model_request(request, false, cx);
    }
    fn check_model_request(&mut self, request: Request, force: bool, cx: &mut Context<Self>) {
        if request.provider == AsrProvider::Api {
            return;
        }
        let key = request.key();
        let state = &mut self.settings_ui.model_diagnostics;
        if !force && state.entries.contains_key(&key) {
            return;
        }
        let generation = state
            .entries
            .get(&key)
            .map_or(1, |entry| entry.generation + 1);
        state.entries.insert(
            key.clone(),
            Entry {
                request: request.clone(),
                generation,
                checking: true,
                result: None,
                cache_directories: Default::default(),
            },
        );
        // inspect() 会对数 GB 的模型文件做同步 SHA-256，必须离开 executor；
        // 见 crate::spawn_blocking_io 的说明
        let work = crate::spawn_blocking_io(move || {
            let result = course2md::models::status::inspect_with_links(
                request.provider,
                &request.model,
                &request.root,
                &request.linked_dirs,
            )
            .map_err(|error| format!("{error:#}"));
            let directories = result
                .as_ref()
                .ok()
                .into_iter()
                .flat_map(|status| &status.parts)
                .filter(|part| part.path.is_dir())
                .map(|part| part.path.clone())
                .collect();
            (result, directories)
        });
        cx.spawn(async move |this, cx| {
            let Ok((result, cache_directories)) = work.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(entry) = this.settings_ui.model_diagnostics.entries.get_mut(&key)
                    && entry.generation == generation
                {
                    entry.checking = false;
                    entry.result = Some(result);
                    entry.cache_directories = cache_directories;
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub fn refresh_model_diagnostics(&mut self, cx: &mut Context<Self>) {
        let mut requests = self
            .settings_ui
            .model_diagnostics
            .entries
            .values()
            .map(|entry| (entry.request.key(), entry.request.clone()))
            .collect::<BTreeMap<_, _>>();
        let default = self.default_model_request();
        requests.insert(default.key(), default);
        if let Some(request) = self.active_preparation().cloned() {
            requests.insert(request.key(), request);
        }
        for request in requests.into_values() {
            self.check_model_request(request, true, cx);
        }
    }
    pub(super) fn ensure_settings_model_diagnostic(&mut self, cx: &mut Context<Self>) {
        self.check_model_request(self.default_model_request(), false, cx);
    }
    pub fn model_preparation_args(&self) -> Vec<String> {
        let request = self
            .settings_ui
            .model_diagnostics
            .preparing
            .clone()
            .unwrap_or_else(|| self.default_model_request());
        vec![
            "models".into(),
            "prepare".into(),
            "--provider".into(),
            request.provider.as_str().into(),
            "--model".into(),
            request.model,
            "--dir".into(),
            request.root.display().to_string(),
            "--json".into(),
        ]
    }
    fn begin_model_preparation(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.message = Some(job_busy().into());
            cx.notify();
            return;
        }
        let state = &mut self.settings_ui.model_diagnostics;
        state.preparing = Some(request);
        state.outcome = None;
        state.details = false;
        self.start_model_preparation(cx);
    }
    pub fn model_preparation_finished(
        &mut self,
        success: bool,
        cancelled: bool,
        cx: &mut Context<Self>,
    ) {
        let request = self
            .settings_ui
            .model_diagnostics
            .preparing
            .take()
            .unwrap_or_else(|| self.default_model_request());
        let name = course2md::config::model_label(&request.model);
        let message = if success {
            course2md::tr!("{} 已准备完成", name)
        } else if cancelled {
            course2md::tr!("{} 的准备已暂停", name)
        } else {
            course2md::tr!(
                "{} 的准备未完成：{}",
                name,
                self.task_error
                    .as_deref()
                    .unwrap_or(course2md::tr!("准备失败"))
            )
        };
        let error = !success && !cancelled;
        let cancelled = cancelled && !success;
        self.onboarding.apply_model_preparation_result(
            &request.key(),
            (message.clone(), error),
            cancelled,
        );
        self.settings_ui.model_diagnostics.outcome = Some(Outcome {
            key: request.key(),
            message,
            error,
            cancelled,
        });
        self.refresh_model_diagnostics(cx);
        cx.notify();
    }
    /// Why the engine cannot run here; `None` while detection is pending.
    pub(crate) fn engine_issue(&self, provider: AsrProvider) -> Option<DeviceIssue> {
        device_issue(provider, self.environment.as_ref()?)
    }
    pub(crate) fn engine_issue_for(
        &self,
        provider: AsrProvider,
        model: Option<&str>,
    ) -> Option<DeviceIssue> {
        device_issue_for_model(provider, model, self.environment.as_ref()?)
    }
    fn model_device_issue_for(&self, provider: AsrProvider, model: Option<&str>) -> Option<String> {
        self.engine_issue_for(provider, model)
            .map(|issue| issue.message().to_owned())
    }
    /// 关联已有外部模型文件夹（只检查用户手选目录，不全盘扫描；解除关联不删除磁盘文件）。
    pub(crate) fn link_external_model_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(course2md::tr!("选择已有模型文件夹（仅关联，不会搬动或删除文件）").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(selected))) = paths.await else {
                return;
            };
            let Some(folder) = selected.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let mut next = this.generation_edit_base();
                if !next.options.linked_model_dirs.contains(&folder) {
                    next.options.linked_model_dirs.push(folder);
                    if this.commit_generation(next, cx) {
                        this.refresh_model_diagnostics(cx);
                    }
                }
            });
        })
        .detach();
    }
    /// 解除外部模型目录关联（仅从配置列表移除引用，绝不删除磁盘上的外部模型文件）。
    pub(crate) fn unlink_external_model_dir(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let mut next = self.generation_edit_base();
        let before = next.options.linked_model_dirs.len();
        next.options.linked_model_dirs.retain(|p| p != dir);
        if next.options.linked_model_dirs.len() != before && self.commit_generation(next, cx) {
            self.refresh_model_diagnostics(cx);
        }
    }
    fn model_runtime_repair(
        &self,
        provider: AsrProvider,
        model: &str,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut view = v_flex().w_full().min_w_0().gap_2();
        let issue = self.engine_issue_for(provider, Some(model));
        if matches!(issue, Some(DeviceIssue::Engine | DeviceIssue::AppleRuntime)) {
            return view.child(
                control(SharedString::from(format!("model-reinstall-{key}")))
                    .settings_text()
                    .icon(icons::download())
                    .label(course2md::tr!("下载完整应用"))
                    .self_start()
                    .on_click(|_, _, cx| {
                        cx.open_url(
                            "https://github.com/evanielyforquilhinha-hub/course2md-learning/releases",
                        )
                    }),
            );
        }
        if matches!(
            issue,
            Some(DeviceIssue::LlamaMissing | DeviceIssue::WhisperMissing)
        ) {
            view = view.child(
                control(SharedString::from(format!(
                    "model-switch-sensevoice-{key}"
                )))
                .settings_text()
                .primary()
                .icon(icons::mic())
                .label(course2md::tr!("改用 SenseVoice（默认推荐）"))
                .self_start()
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut next = this.generation_edit_base();
                    next.select_provider(Some(AsrProvider::Cpu));
                    next.options.asr_model = Some(course2md::config::SENSEVOICE_MODEL.into());
                    next.local_model_draft = None;
                    if this.commit_generation(next, cx) {
                        this.refresh_model_diagnostics(cx);
                    }
                })),
            );
        }
        if issue == Some(DeviceIssue::WhisperMissing) {
            view = view
                .child(
                    control(SharedString::from(format!(
                        "model-whisper-install-help-{key}"
                    )))
                    .settings_text()
                    .icon(icons::external_link())
                    .label(course2md::tr!("查看 whisper.cpp 安装说明"))
                    .self_start()
                    .on_click(|_, _, cx| {
                        cx.open_url("https://github.com/ggml-org/whisper.cpp/releases")
                    }),
                )
                .child(
                    settings_value(
                        SharedString::from(format!("model-whisper-path-help-{key}")),
                        course2md::tr!(
                            "安装 whisper.cpp，确保可在终端运行 whisper-cli，或直接改用内置支持的 SenseVoice"
                        ),
                    )
                    .text_sm(),
                );
        }
        if issue == Some(DeviceIssue::LlamaMissing) {
            view = view.child(
                control(SharedString::from(format!(
                    "model-llama-install-help-{key}"
                )))
                .settings_text()
                .icon(icons::external_link())
                .label(course2md::tr!("查看 llama.cpp 安装说明"))
                .self_start()
                .on_click(|_, _, cx| {
                    cx.open_url("https://github.com/ggml-org/llama.cpp#quick-start")
                }),
            );
            if cfg!(target_os = "macos") {
                view = view
                    .child(
                        settings_value(
                            SharedString::from(format!("model-llama-install-command-{key}")),
                            course2md::tr!("需要 Homebrew；安装后重新打开应用"),
                        )
                        .text_sm(),
                    )
                    .child(
                        control(SharedString::from(format!(
                            "model-copy-llama-install-{key}"
                        )))
                        .settings_text()
                        .icon(icons::content_copy())
                        .label(course2md::tr!("复制安装命令"))
                        .self_start()
                        .on_click(|_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                "brew install llama.cpp".into(),
                            ))
                        }),
                    );
            } else {
                view = view.child(
                    settings_value(
                        SharedString::from(format!("model-llama-path-help-{key}")),
                        course2md::tr!(
                            "安装 llama.cpp，确保可在终端直接运行 llama-server，然后重新打开应用"
                        ),
                    )
                    .text_sm(),
                );
            }
        }
        if issue == Some(DeviceIssue::NpuRuntime) {
            view = view.child(
                control(SharedString::from(format!(
                    "model-python-install-help-{key}"
                )))
                .settings_text()
                .icon(icons::external_link())
                .label(course2md::tr!("查看 uv 安装说明"))
                .self_start()
                .on_click(|_, _, cx| {
                    cx.open_url("https://docs.astral.sh/uv/getting-started/installation/")
                }),
            );
        }
        view
    }
    pub fn model_readiness_panel(
        &self,
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.model_readiness_panel_with(provider, model, root, true, window, cx)
    }
    /// `provider_row`：是否展示「本机引擎」行。工作台的选择器已是方式事实来源，传 false；
    /// 设置页的模型管理面板传 true（面板独立承担状态摘要）。
    pub fn model_readiness_panel_with(
        &self,
        provider: AsrProvider,
        model: Option<&str>,
        root: &Path,
        provider_row: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let linked = self.linked_model_dirs();
        let request = Request::with_links(provider, model, root, linked);
        let key = request.key();
        let entry = self.settings_ui.model_diagnostics.entries.get(&key);
        let checking = entry.is_none_or(Entry::checking);
        let status = entry
            .and_then(Entry::result)
            .and_then(|result| result.as_ref().ok());
        let (mut view, cache_action, cache_details) =
            self.model_status_section(provider, &request, provider_row, cx);
        let (actions, extras) = self.model_prepare_actions(&request, checking, status, window, cx);
        for extra in extras {
            view = view.child(extra);
        }
        view.child(
            // These are complete groups, not auto-width siblings competing for
            // intrinsic space. In particular, a full-width metadata value must
            // never be measured beside the preparation buttons in an auto row.
            v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(actions.w_full())
                .children(cache_action),
        )
        .when_some(cache_details, |view, details| view.child(details))
    }

    /// Status rows: engine, model name, device issue with repair guidance,
    /// check progress, cache state summary and expandable cache details.
    fn model_status_section(
        &self,
        provider: AsrProvider,
        request: &Request,
        provider_row: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Option<Div>, Option<AnyElement>) {
        let key = request.key();
        let entry = self.settings_ui.model_diagnostics.entries.get(&key);
        let device_issue = self.model_device_issue_for(provider, Some(&request.model));
        let mut cache_details = None;
        let mut cache_action = None;
        let mut view = v_flex().w_full().min_w_0();
        if provider_row {
            view = view.child(model_status_row(
                SharedString::from(format!("model-provider-label-{key}")),
                course2md::tr!("本机引擎"),
                settings_value(
                    SharedString::from(format!("model-provider-{key}")),
                    provider_name(provider),
                )
                .w_auto(),
                true,
            ));
        }
        view = view.child(model_status_row(
            SharedString::from(format!("model-name-label-{key}")),
            course2md::tr!("模型"),
            settings_value(
                SharedString::from(format!("model-name-{key}")),
                model_label(&request.model),
            )
            .w_auto(),
            true,
        ));
        if let Some(issue) = &device_issue {
            view = view
                .child(settings_detail_row(
                    SharedString::from(format!("model-device-label-{key}")),
                    course2md::tr!("设备状态"),
                    settings_value(
                        SharedString::from(format!("model-device-problem-{key}")),
                        issue.clone(),
                    )
                    .text_color(color(DANGER)),
                ))
                .child(self.model_runtime_repair(provider, &request.model, &key, cx));
        }
        let checking = entry.is_none_or(Entry::checking);
        let status = entry
            .and_then(Entry::result)
            .and_then(|result| result.as_ref().ok());
        if checking {
            view = view.child(model_status_row(
                SharedString::from(format!("model-checking-label-{key}")),
                course2md::tr!("模型状态"),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(crate::motion::spinner(
                        SharedString::from(format!("model-check-spinner-{key}")),
                        cx,
                    ))
                    .child(
                        settings_value(
                            SharedString::from(format!("model-checking-{key}")),
                            course2md::tr!("正在检查模型…"),
                        )
                        .w_auto()
                        .role(Role::Status),
                    ),
                false,
            ));
        }
        if let Some(Err(error)) = entry.and_then(Entry::result) {
            view = view.child(settings_detail_row(
                SharedString::from(format!("model-check-error-label-{key}")),
                course2md::tr!("检查结果"),
                settings_value(
                    SharedString::from(format!("model-check-error-{key}")),
                    course2md::tr!("检查失败：{}", error),
                )
                .text_color(color(DANGER)),
            ));
        }
        if let Some(status) = status {
            let (kind, label, description) = if self.is_preparing(&key) {
                (BadgeKind::Progress, course2md::tr!("准备中"), None)
            } else {
                let (kind, label) = cache_state_label(status.state);
                let description = (status.state == CacheState::Unsupported)
                    .then(|| course2md::tr!("请选择这种识别方式支持的模型"));
                (kind, label, description)
            };
            view = view.child(model_status_row(
                SharedString::from(format!("model-state-label-{key}")),
                course2md::tr!("模型状态"),
                badge(kind).text_size(TEXT_SETTINGS_AUX).child(label),
                false,
            ));
            if matches!(provider, AsrProvider::Cpu | AsrProvider::Gpu) {
                let plan = course2md::models::install_plan(
                    &request.model,
                    &request.root,
                    &request.linked_dirs,
                );
                let download_summary = if plan.total_download_bytes == 0 {
                    if plan.is_external {
                        course2md::tr!("已复用外部模型（无需下载；解除关联不会删除文件）").into()
                    } else {
                        course2md::tr!("已就绪（无需下载）").into()
                    }
                } else if plan.runtime_download_bytes > 0 {
                    course2md::tr!(
                        "约 {}（含识别运行库 {}）",
                        crate::activity::bytes(plan.total_download_bytes),
                        crate::activity::bytes(plan.runtime_download_bytes)
                    )
                } else {
                    course2md::tr!("约 {}", crate::activity::bytes(plan.total_download_bytes))
                };
                view = view
                    .child(settings_detail_row(
                        SharedString::from(format!("model-pros-label-{key}")),
                        course2md::tr!("特点"),
                        settings_value(
                            SharedString::from(format!("model-pros-{key}")),
                            plan.pros,
                        )
                        .text_size(TEXT_SETTINGS_AUX),
                    ))
                    .child(settings_detail_row(
                        SharedString::from(format!("model-cons-label-{key}")),
                        course2md::tr!("注意"),
                        settings_value(
                            SharedString::from(format!("model-cons-{key}")),
                            plan.cons,
                        )
                        .text_size(TEXT_SETTINGS_AUX)
                        .text_color(color(GRAY)),
                    ))
                    .child(settings_detail_row(
                        SharedString::from(format!("model-download-size-label-{key}")),
                        course2md::tr!("需下载量"),
                        settings_value(
                            SharedString::from(format!("model-download-size-{key}")),
                            download_summary,
                        )
                        .text_size(TEXT_SETTINGS_AUX),
                    ))
                    .child(settings_detail_row(
                        SharedString::from(format!("model-source-label-{key}")),
                        course2md::tr!("来源"),
                        settings_value(
                            SharedString::from(format!("model-source-{key}")),
                            plan.source,
                        )
                        .text_size(TEXT_SETTINGS_AUX)
                        .text_color(color(GRAY)),
                    ))
                    .child(settings_detail_row(
                        SharedString::from(format!("model-dest-label-{key}")),
                        course2md::tr!("保存位置"),
                        settings_value(
                            SharedString::from(format!("model-dest-{key}")),
                            plan.destination.display().to_string(),
                        )
                        .text_size(TEXT_SETTINGS_AUX)
                        .text_color(color(GRAY)),
                    ));
            }
            if let Some(description) = description {
                view = view.child(
                    theme::supporting_info(
                        SharedString::from(format!("model-state-{key}")),
                        description,
                    )
                    .text_size(TEXT_SETTINGS_AUX),
                );
            }
            let detail_key = key.clone();
            let cache_open = self
                .settings_ui
                .model_diagnostics
                .cache_details
                .contains(&key);
            let mut cache = v_flex().w_full().min_w_0().gap_3();
            for (index, part) in status.parts.iter().enumerate() {
                let path = part.path.clone();
                let mut part_details = v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(
                        settings_value(
                            SharedString::from(format!("model-cache-path-{key}-{index}")),
                            part.path.display().to_string(),
                        )
                        .text_size(TEXT_SETTINGS_AUX)
                        .text_color(color(GRAY)),
                    )
                    .when(
                        entry.is_some_and(|entry| entry.cache_directories.contains(&path)),
                        |view| {
                            view.child(
                                quiet(SharedString::from(format!(
                                    "open-model-cache-{key}-{index}"
                                )))
                                .settings_text()
                                .icon(icons::folder_open())
                                .label(course2md::tr!("打开模型文件夹"))
                                .accessibility_label(course2md::tr!(
                                    "打开 {} 的模型文件夹：{}",
                                    part.name,
                                    part.path.display()
                                ))
                                .self_end()
                                .on_click(move |_, _, cx| cx.open_with_system(&path)),
                            )
                        },
                    );
                if !part.missing.is_empty() {
                    part_details = part_details.child(settings_value(
                        SharedString::from(format!("model-missing-files-{key}-{index}")),
                        course2md::tr!(
                            "缺少或尚未验证：{}",
                            part.missing.join(course2md::tr!("、"))
                        ),
                    ));
                }
                cache = cache.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .p_4()
                        .bg(color(SURFACE))
                        .border_1()
                        .border_color(color(CARD_LINE))
                        .rounded(RADIUS_CARD)
                        .child(
                            semantic_label(
                                SharedString::from(format!("model-cache-part-label-{key}-{index}")),
                                part.name.clone(),
                                icons::storage(),
                            )
                            .w_full()
                            .min_w_0(),
                        )
                        .child(part_details),
                );
            }
            cache_action = Some(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        quiet(SharedString::from(format!("model-cache-details-{key}")))
                            .settings_text()
                            .ml(-crate::theme::QUIET_INSET)
                            .icon(icons::folder_open())
                            .label(if cache_open {
                                course2md::tr!("收起模型文件")
                            } else {
                                course2md::tr!("查看模型文件")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this
                                    .settings_ui
                                    .model_diagnostics
                                    .cache_details
                                    .remove(&detail_key)
                                {
                                    this.settings_ui
                                        .model_diagnostics
                                        .cache_details
                                        .insert(detail_key.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .when(status.bytes > 0, |row| {
                        row.child(
                            settings_value(
                                SharedString::from(format!("model-cached-size-{key}")),
                                course2md::tr!("占用空间 {}", crate::activity::bytes(status.bytes)),
                            )
                            .w_auto()
                            .max_w_full()
                            .flex_shrink_0()
                            .text_size(TEXT_SETTINGS_AUX)
                            .text_color(color(GRAY)),
                        )
                    }),
            );
            cache_details = Some(crate::motion::disclosure(
                SharedString::from(format!("model-cache-content-{key}")),
                cache_open,
                cache,
            ));
            if let Some(error) = &status.last_error {
                view = view.child(settings_detail_row(
                    SharedString::from(format!("model-last-error-label-{key}")),
                    course2md::tr!("上次准备"),
                    settings_value(
                        SharedString::from(format!("model-last-error-{key}")),
                        course2md::tr!("未完成：{}", error),
                    )
                    .text_color(color(DANGER)),
                ));
            }
        }
        (view, cache_action, cache_details)
    }

    /// Action row (recheck / pause / prepare) and the transient rows it owns:
    /// prepare progress, download transfers, and queue/network-scope notes.
    fn model_prepare_actions(
        &self,
        request: &Request,
        checking: bool,
        status: Option<&LocalModelStatus>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Vec<AnyElement>) {
        let mut extras: Vec<AnyElement> = Vec::new();
        let request = request.clone();
        let provider = request.provider;
        let key = &request.key();
        let device_issue = self.engine_issue_for(provider, Some(&request.model));
        let active = self.is_preparing(key);
        let request_for_check = request.clone();
        let recheck = outline_pill(SharedString::from(format!("recheck-model-{key}")))
            .settings_text()
            .icon(icons::refresh())
            .label(course2md::tr!("重新检查模型"))
            .disabled(checking || active)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.check_model_request(request_for_check.clone(), true, cx)
            }));
        let link_external = outline_pill(SharedString::from(format!("link-model-dir-{key}")))
            .settings_text()
            .icon(icons::folder_open())
            .label(course2md::tr!("关联已有模型文件夹"))
            .disabled(active)
            .on_click(cx.listener(|this, _, window, cx| {
                this.link_external_model_dir(window, cx);
            }));
        let mut actions = h_flex().w_full().min_w_0().gap_2().flex_wrap();

        let prepare_allowed = self.environment.is_some()
            && device_issue.is_none()
            && status.is_some_and(|status| status.can_prepare);
        if !request.linked_dirs.is_empty() {
            let mut linked_list = v_flex().w_full().min_w_0().gap_2();
            for (idx, dir) in request.linked_dirs.iter().enumerate() {
                let dir_to_remove = dir.clone();
                linked_list = linked_list.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .child(
                            settings_value(
                                SharedString::from(format!("linked-model-dir-{key}-{idx}")),
                                course2md::tr!("已关联外部目录：{}", dir.display()),
                            )
                            .flex_1()
                            .min_w_0()
                            .text_size(TEXT_SETTINGS_AUX)
                            .text_color(color(GRAY)),
                        )
                        .child(
                            quiet(SharedString::from(format!("unlink-model-dir-{key}-{idx}")))
                                .settings_text()
                                .icon(icons::close())
                                .label(course2md::tr!("解除关联"))
                                .tooltip(course2md::tr!("仅解除关联，不删除磁盘上的外部模型文件"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.unlink_external_model_dir(&dir_to_remove, cx);
                                })),
                        ),
                );
            }
            extras.push(linked_list.into_any_element());
        }
        if active {
            extras.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(crate::motion::spinner("model-prepare-spinner", cx))
                    .child(
                        settings_value(
                            "active-model-prepare",
                            course2md::tr!("正在准备 {}", model_label(&request.model)),
                        )
                        .role(Role::Status),
                    )
                    .into_any_element(),
            );
            for (index, (stage, progress)) in self
                .progress
                .iter()
                .filter(|(stage, progress)| {
                    crate::activity::is_model_transfer_stage(stage)
                        && progress.has_samples()
                        && !progress.done
                })
                .enumerate()
            {
                extras.push(
                    crate::motion::transfer_status(
                        ("model-download-progress", index),
                        crate::activity::model_transfer_phase(stage, progress.phase.as_deref()),
                        &progress.transfer_metrics(stage, true),
                        progress.fraction(),
                        window,
                        cx,
                    )
                    .into_any_element(),
                );
            }
            actions = actions.child(
                control("stop-model-preparation")
                    .settings_text()
                    .icon(icons::pause())
                    .label(if self.cancelling {
                        course2md::tr!("正在暂停…")
                    } else {
                        course2md::tr!("暂停准备")
                    })
                    .disabled(self.cancelling)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(job) = &this.job {
                            job.cancel();
                            this.cancelling = true;
                            cx.notify();
                        }
                    })),
            );
        } else if prepare_allowed {
            let loaded = status.is_some_and(|status| status.state == CacheState::Loaded);
            let label = model_action_label(provider, status.map(|status| &status.state));
            actions = actions.child(
                control(SharedString::from(format!("prepare-model-{key}")))
                    .settings_text()
                    .icon(if loaded {
                        icons::refresh()
                    } else {
                        icons::download()
                    })
                    .when(loaded, |button| button.ghost())
                    .when(!loaded, |button| button.primary())
                    .label(label)
                    .accessibility_label(course2md::tr!(
                        "{}：{} · {}",
                        label,
                        provider_name(provider),
                        model_label(&request.model)
                    ))
                    .disabled(self.job.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.begin_model_preparation(request.clone(), cx)
                    })),
            );
            if self.job.is_some() && !loaded {
                extras.push(
                    settings_value(
                        SharedString::from(format!("model-waits-for-job-{key}")),
                        job_busy(),
                    )
                    .text_sm()
                    .into_any_element(),
                );
            }
        }
        (actions.child(link_external).child(recheck), extras)
    }

    pub(super) fn model_diagnostics_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let request = self.default_model_request();
        // 使用语音服务识别时没有本地模型可检查：整组省略，而不是重述识别方式
        let mut view = v_flex().w_full().min_w_0().gap_6();
        if request.provider != AsrProvider::Api {
            view = view.child(
                crate::settings_ui::SettingsGroup::new(
                    "model-diagnostic-default",
                    course2md::tr!("默认识别模型"),
                )
                .child(crate::settings_ui::setting_surface().child(
                    self.model_readiness_panel(
                        request.provider,
                        Some(&request.model),
                        &request.root,
                        window,
                        cx,
                    ),
                )),
            );
        }
        if let Some(active) = self.active_preparation()
            && active.key() != request.key()
        {
            view = view.child(
                settings_detail_group(
                    "other-active-model",
                    icons::storage(),
                    course2md::tr!("正在准备的模型"),
                )
                .child(self.model_readiness_panel(
                    active.provider,
                    Some(&active.model),
                    &active.root,
                    window,
                    cx,
                )),
            );
        }
        let outcome = self.settings_ui.model_diagnostics.outcome.as_ref();
        if let Some(outcome) = outcome {
            view = view.child(
                settings_value("model-prepare-result", outcome.message.clone())
                    .role(Role::Status)
                    .text_color(color(if outcome.error { DANGER } else { INK })),
            );
        }
        // Logs belong to the last model job: shown while it runs and after it ends.
        if self.kind == Kind::Models
            && !self.logs.is_empty()
            && (self.job.is_some() || outcome.is_some())
        {
            view = view.child(
                control("model-preparation-details")
                    .settings_text()
                    .icon(icons::info())
                    .ghost()
                    .label(if self.settings_ui.model_diagnostics.details {
                        course2md::tr!("收起准备详情")
                    } else {
                        course2md::tr!("查看准备详情")
                    })
                    .self_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_ui.model_diagnostics.details =
                            !this.settings_ui.model_diagnostics.details;
                        cx.notify();
                    })),
            );
            if self.settings_ui.model_diagnostics.details {
                view = view.child(
                    settings_detail_group(
                        "model-preparation-log-heading",
                        icons::task(),
                        course2md::tr!("准备日志"),
                    )
                    .child(
                        settings_value("model-preparation-log", {
                            let tail = self.logs.len().saturating_sub(LOG_TAIL);
                            let lines: Vec<&str> =
                                self.logs.range(tail..).map(String::as_str).collect();
                            lines.join("\n")
                        })
                        .text_size(TEXT_SETTINGS_AUX),
                    ),
                );
            }
        }
        view
    }
    pub(super) fn model_hardware_details(&self, cx: &mut Context<Self>) -> Div {
        let request = self.default_model_request();
        let Some(environment) = &self.environment else {
            return v_flex();
        };
        let mut hardware = settings_detail_group(
            "model-hardware-heading",
            icons::computer(),
            course2md::tr!("设备与运行时"),
        );
        for (id, label, value) in [
            (
                "cpu-device",
                course2md::tr!("CPU 架构"),
                match std::env::consts::ARCH {
                    "aarch64" if cfg!(target_os = "macos") => course2md::tr!("Apple 芯片 (arm64)"),
                    "aarch64" => "ARM (arm64)",
                    "x86_64" => "Intel / AMD (x86_64)",
                    other => other,
                },
            ),
            (
                "apple-device",
                course2md::tr!("Apple 平台"),
                if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                    course2md::tr!("原生运行于 Apple 芯片")
                } else {
                    course2md::tr!("当前平台不适用")
                },
            ),
            (
                "sherpa-runtime",
                course2md::tr!("SenseVoice 运行库"),
                if environment.sherpa {
                    course2md::tr!("已检测到")
                } else if course2md::sherpa::platform_runtime_asset().is_some() {
                    course2md::tr!("未安装（确认下载模型时一并按需安装）")
                } else {
                    course2md::tr!("未检测到")
                },
            ),
            (
                "whisper-runtime",
                course2md::tr!("Whisper 运行库"),
                if environment.whisper {
                    course2md::tr!("已检测到")
                } else {
                    course2md::tr!("未检测到（仅 Whisper 模型需要）")
                },
            ),
            (
                "gpu-device",
                "GPU",
                environment.gpu.as_deref().unwrap_or(if environment.llama {
                    course2md::tr!("未检测到")
                } else {
                    course2md::tr!("无法检查（缺少 llama-server）")
                }),
            ),
            (
                "npu-device",
                "Intel NPU",
                if environment.npu_device {
                    course2md::tr!("已检测到设备")
                } else {
                    course2md::tr!("未检测到设备")
                },
            ),
            (
                "npu-runtime",
                course2md::tr!("NPU 启动器"),
                if environment.npu_runtime {
                    course2md::tr!("已找到")
                } else {
                    course2md::tr!("未找到 uv 或 Python")
                },
            ),
            (
                "apple-runtime",
                course2md::tr!("Apple 识别程序"),
                if environment.apple {
                    course2md::tr!("已检测到")
                } else {
                    course2md::tr!("不完整")
                },
            ),
        ]
        .into_iter()
        .filter(|(id, _, _)| match *id {
            "apple-device" | "apple-runtime" => cfg!(target_os = "macos"),
            "npu-device" | "npu-runtime" => {
                !cfg!(target_os = "macos") || request.provider == AsrProvider::Npu
            }
            _ => true,
        }) {
            hardware = hardware.child(settings_detail_row(
                SharedString::from(format!("{id}-label")),
                label,
                settings_value(id, value.to_owned()),
            ));
        }
        let alternatives =
            LOCAL_ENGINES.map(|provider| (provider, device_issue(provider, environment).is_none()));
        let available = alternatives
            .into_iter()
            .filter(|(_, available)| *available)
            .map(|(provider, _)| provider_name(provider))
            .collect::<Vec<_>>();
        if !available.is_empty() {
            hardware = hardware.child(settings_detail_row(
                "available-local-model-providers-label",
                course2md::tr!("可用识别方式"),
                settings_value(
                    "available-local-model-providers",
                    available.join(course2md::tr!("、")),
                ),
            ));
        }
        if self
            .model_device_issue_for(request.provider, Some(&request.model))
            .is_some()
        {
            hardware = hardware.child(
                h_flex().gap_2().flex_wrap().children(
                    alternatives
                        .into_iter()
                        .filter(|(provider, available)| *available && *provider != request.provider)
                        .map(|(provider, _)| {
                            control(SharedString::from(format!(
                                "choose-available-model-{}",
                                provider.as_str()
                            )))
                            .settings_text()
                            .icon(icons::mic())
                            .label(course2md::tr!("默认改用 {}", provider_name(provider)))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let mut value = this.generation_edit_base();
                                    value.select_provider(Some(provider));
                                    value.options.asr_model = Some(
                                        if matches!(provider, AsrProvider::Cpu | AsrProvider::Gpu) {
                                            this.recommended_local_model().into()
                                        } else {
                                            course2md::config::DEFAULT_ASR_MODEL.into()
                                        },
                                    );
                                    if this.commit_generation(value, cx) {
                                        this.refresh_model_diagnostics(cx);
                                    }
                                },
                            ))
                        }),
                ),
            );
        }
        hardware
    }
    pub(super) fn default_model_readiness_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let request = self.default_model_request();
        self.model_readiness_panel(
            request.provider,
            Some(&request.model),
            &request.root,
            window,
            cx,
        )
    }

    /// One-line readiness conclusion for the generation group main flow; the full
    /// panel stays behind 技术详情.
    pub(super) fn default_model_conclusion(&self) -> (bool, String) {
        let request = self.default_model_request();
        if request.provider == AsrProvider::Api {
            return (true, course2md::tr!("使用语音服务识别").into());
        }
        if self.model_device_issue_for(request.provider, Some(&request.model)).is_some() {
            return (
                false,
                course2md::tr!("所选识别方式暂不可用，可在模型管理中查看原因").into(),
            );
        }
        let entry = self
            .settings_ui
            .model_diagnostics
            .entries
            .get(&request.key());
        if entry.is_none_or(Entry::checking) {
            return (true, course2md::tr!("正在检查识别模型…").into());
        }
        if entry.and_then(Entry::result).is_some_and(Result::is_err) {
            return (
                false,
                course2md::tr!("模型检查未完成，可在模型管理中查看原因并重试").into(),
            );
        }
        match entry
            .and_then(Entry::result)
            .and_then(|result| result.as_ref().ok())
            .map(|status| &status.state)
        {
            Some(state @ (CacheState::Loaded | CacheState::Cached)) => {
                (true, cache_state_label(*state).1.into())
            }
            Some(CacheState::Missing | CacheState::Partial) => {
                (false, course2md::tr!("尚未安装，确认后按需下载").into())
            }
            Some(CacheState::Unsupported) => (
                false,
                course2md::tr!("当前识别方式不支持所选模型，请选择其他模型").into(),
            ),
            None => (true, course2md::tr!("尚未检查识别模型").into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::choose_recommended_local_model;
    use course2md::config::{DEFAULT_ASR_MODEL, RECOMMENDED_NEW_LOCAL_MODEL};

    #[test]
    fn recommended_model_defaults_to_sensevoice_until_llama_is_confirmed() {
        // 环境尚未探测完成时，即使磁盘存在旧 Qwen3 缓存，也不能误选 Qwen3
        assert_eq!(
            choose_recommended_local_model(DEFAULT_ASR_MODEL, true, None),
            RECOMMENDED_NEW_LOCAL_MODEL
        );
        // 明确未安装 llama-server 时，强制回退 SenseVoice
        assert_eq!(
            choose_recommended_local_model(DEFAULT_ASR_MODEL, true, Some(false)),
            RECOMMENDED_NEW_LOCAL_MODEL
        );
        // 仅在既有 Qwen3 缓存且 llama-server 确认可用时，才复用 Qwen3
        assert_eq!(
            choose_recommended_local_model(DEFAULT_ASR_MODEL, true, Some(true)),
            DEFAULT_ASR_MODEL
        );
        // 全新机器即使有 llama-server，没有旧缓存也默认推荐轻量 SenseVoice
        assert_eq!(
            choose_recommended_local_model(RECOMMENDED_NEW_LOCAL_MODEL, false, Some(true)),
            RECOMMENDED_NEW_LOCAL_MODEL
        );
    }
}
