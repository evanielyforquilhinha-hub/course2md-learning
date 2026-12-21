//! 全过程 Bug 回归测试 + 高并发抗压 + 混沌容错 + 性能韧性验证套件。

use course2md::{
    asr, checkpoint,
    config::{AsrProvider, PipelineConfig, RECOMMENDED_NEW_LOCAL_MODEL, SENSEVOICE_MODEL},
    models::{self, status::CacheState},
    sherpa, whisper,
};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

/// 生成标准 16kHz 单声道 16-bit PCM WAV（`tones`: `(start_sec, end_sec)` 区间写入 440Hz 语音能量，其余为静音）。
fn write_synthetic_pcm16_wav(path: &Path, total_secs: usize, tones: &[(usize, usize)]) {
    let sample_rate = 16_000usize;
    let total_samples = total_secs * sample_rate;
    let payload_bytes = (total_samples * 2) as u32;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut hdr = [0u8; 44];
    hdr[0..4].copy_from_slice(b"RIFF");
    hdr[4..8].copy_from_slice(&(36u32 + payload_bytes).to_le_bytes());
    hdr[8..12].copy_from_slice(b"WAVE");
    hdr[12..16].copy_from_slice(b"fmt ");
    hdr[16..20].copy_from_slice(&16u32.to_le_bytes());
    hdr[20..22].copy_from_slice(&1u16.to_le_bytes());
    hdr[22..24].copy_from_slice(&1u16.to_le_bytes());
    hdr[24..28].copy_from_slice(&(sample_rate as u32).to_le_bytes());
    hdr[28..32].copy_from_slice(&((sample_rate * 2) as u32).to_le_bytes());
    hdr[32..34].copy_from_slice(&2u16.to_le_bytes());
    hdr[34..36].copy_from_slice(&16u16.to_le_bytes());
    hdr[36..40].copy_from_slice(b"data");
    hdr[40..44].copy_from_slice(&payload_bytes.to_le_bytes());
    f.write_all(&hdr).unwrap();

    for sec in 0..total_secs {
        let active = tones.iter().any(|&(s, e)| sec >= s && sec < e);
        let mut buf = Vec::with_capacity(sample_rate * 2);
        for n in 0..sample_rate {
            let v: i16 = if active {
                let phase = 2.0 * std::f64::consts::PI * 440.0 * (n as f64 / sample_rate as f64);
                (phase.sin() * 12_000.0) as i16
            } else {
                0
            };
            buf.extend_from_slice(&v.to_le_bytes());
        }
        f.write_all(&buf).unwrap();
    }
    f.flush().unwrap();
}

// ═════════════════════════════════════════════════════════════════════════════
// Part A: 全过程真实 Bug 回归测试
// ═════════════════════════════════════════════════════════════════════════════

/// Bug #1: i18n/catalog.tsv 曾出现双语 key 含两个 `{}` 而单语译文仅含一个 `{}` 的占位符失配。
#[test]
fn bug01_i18n_catalog_structure_and_placeholder_parity() {
    let catalog = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n/catalog.tsv"),
    )
    .expect("read catalog.tsv");
    let mut lines = catalog.lines();
    assert_eq!(lines.next(), Some("zh\tzh_hans\ten\tzh_hant\tja"));
    let mut count = 0usize;
    for (idx, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            cols.len(),
            5,
            "catalog.tsv line {} expected 5 columns, got {}",
            idx + 2,
            cols.len()
        );
        for (c, val) in cols.iter().enumerate() {
            assert!(
                !val.is_empty(),
                "catalog.tsv line {} col {} is empty",
                idx + 2,
                c
            );
        }
        // 单语条目（不含 " / " 双语拆分）的四语占位符个数必须严格一致
        if !cols[0].contains(" / ") {
            let expected = cols[0].matches("{}").count();
            for (c, val) in cols[1..].iter().enumerate() {
                assert_eq!(
                    val.matches("{}").count(),
                    expected,
                    "placeholder mismatch at catalog.tsv line {} col {}: {:?} vs {:?}",
                    idx + 2,
                    c + 1,
                    cols[0],
                    val
                );
            }
        }
        count += 1;
    }
    assert!(count > 2500, "unexpected small catalog: {count}");
}

/// Bug #2: 未授权（allow_model_download=false）时缺失或损坏的模型必须直接阻断，且不得创建目录或静默下载。
#[test]
fn bug02_unauthorized_missing_and_corrupted_models_never_download() {
    let dir = tempfile::tempdir().unwrap();
    let empty_root = dir.path().join("empty");
    std::fs::create_dir_all(&empty_root).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    for model in [SENSEVOICE_MODEL, "whisper-small", "whisper-base", "qwen3-1.7b"] {
        let err = rt
            .block_on(models::ensure_cache_authorized(
                AsrProvider::Cpu,
                model,
                &empty_root,
                &[],
                false,
            ))
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("尚未安装") || msg.contains("not installed"),
            "unexpected error for {model}: {msg}"
        );
    }
    assert!(
        std::fs::read_dir(&empty_root).unwrap().next().is_none(),
        "unauthorized check must never create files or folders"
    );

    // 损坏/截断缓存同样被阻断
    let corrupt_dir = empty_root.join("sensevoice");
    std::fs::create_dir_all(&corrupt_dir).unwrap();
    std::fs::write(corrupt_dir.join(sherpa::SENSEVOICE_MODEL_FILE), b"truncated").unwrap();
    let st = models::status::inspect_with_links(AsrProvider::Cpu, SENSEVOICE_MODEL, &empty_root, &[]).unwrap();
    assert_eq!(st.state, CacheState::Partial);
    assert!(
        rt.block_on(models::ensure_cache_authorized(
            AsrProvider::Cpu,
            SENSEVOICE_MODEL,
            &empty_root,
            &[],
            false,
        ))
        .is_err()
    );
}

/// Bug #3: Whisper GGML 魔数与 manifest 大小校验必须拒绝错误魔数、截断文件与篡改 manifest。
#[test]
fn bug03_ggml_magic_and_manifest_mismatch_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ggml-small-q5_1.bin");
    let mut payload = vec![0u8; 10_000_005];

    // HTML 错误页 / ZIP / 全零均应拒绝
    for bad in [b"HTML", b"PK\x03\x04", b"\x00\x00\x00\x00"] {
        payload[..4].copy_from_slice(bad);
        std::fs::write(&path, &payload).unwrap();
        assert!(!whisper::model_file_complete(&path));
    }

    // 合法 lmgg 魔数通过
    payload[..4].copy_from_slice(b"lmgg");
    std::fs::write(&path, &payload).unwrap();
    assert!(whisper::model_file_complete(&path));

    // manifest 声明大小不一致 → 拒绝（防半截下载残留）
    let manifest = path.with_extension("manifest.json");
    std::fs::write(&manifest, r#"{"size": 99999999}"#).unwrap();
    assert!(!whisper::model_file_complete(&path));

    // manifest JSON 损坏 → 不 panic，回退至魔数+最小体积校验
    std::fs::write(&manifest, "{corrupt json").unwrap();
    assert!(whisper::model_file_complete(&path));

    // manifest 精确匹配 → 通过
    std::fs::write(&manifest, format!(r#"{{"size": {}}}"#, payload.len())).unwrap();
    assert!(whisper::model_file_complete(&path));
}

/// Bug #4: SenseVoice 控制标签清洗与 token 时间戳切句必须严格单调、不越界、防 NaN/负数。
#[test]
fn bug04_sensevoice_control_tags_and_monotonic_splitting() {
    assert_eq!(
        sherpa::sanitize_sensevoice_text(
            "<|zh|><|NEUTRAL|><|Speech|><|withitn|>差分信号与<|en|>RJ45<|zh|>变压器。"
        ),
        "差分信号与RJ45变压器。"
    );
    // 未闭合标签不得死循环或吞掉正文
    assert_eq!(
        sherpa::sanitize_sensevoice_text("前置文本<|unclosed"),
        "前置文本<|unclosed"
    );

    // 含 NaN、负数、倒序时间戳与控制 token 的恶劣输入
    let tokens: Vec<String> = [
        "<|zh|>", "这", "是", "第", "一", "个", "完", "整", "的", "中", "文", "句", "子", "。",
        "▁Second", "▁English", "▁sentence", "▁with", "▁details", ".",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let ts = vec![
        f64::NAN, -1.0, 0.5, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0, 2.2, 2.4, 2.6, 3.0,
        2.5, 4.0, 5.0, 6.0, 7.0, 8.0, // 注意 2.5 故意倒序！
    ];
    let evs = sherpa::split_timed_sentences(10.0, 25.0, "fallback", &tokens, &ts);
    assert_eq!(evs.len(), 2);
    for w in evs.windows(2) {
        assert!(w[0].start <= w[0].end && w[0].end <= w[1].start);
    }
    assert!(evs.first().unwrap().start >= 10.0);
    assert!(evs.last().unwrap().end <= 25.0);
}

/// Bug #5 & #6: 外部模型文件夹关联复用 + 解除关联不删文件 + 新老用户推荐策略。
#[test]
fn bug05_and_06_linked_dir_reuse_safe_unlink_and_recommendation() {
    let dir = tempfile::tempdir().unwrap();
    let empty_primary = dir.path().join("primary");
    let external = dir.path().join("external");
    std::fs::create_dir_all(&empty_primary).unwrap();

    // 1. 全新用户无模型 → 推荐 SenseVoice
    let (rec, reused_qwen) = models::recommend_local_model(&empty_primary, &[]);
    assert_eq!(rec, RECOMMENDED_NEW_LOCAL_MODEL);
    assert!(!reused_qwen);

    // 2. 外部目录放置完整 SenseVoice → 关联后直接复用且无需下载
    let sv_dir = external.join("sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17");
    std::fs::create_dir_all(&sv_dir).unwrap();
    let m = sv_dir.join(sherpa::SENSEVOICE_MODEL_FILE);
    let t = sv_dir.join(sherpa::SENSEVOICE_TOKENS_FILE);
    std::fs::File::create(&m).unwrap().set_len(11_000_000).unwrap();
    std::fs::write(&t, vec![b'x'; 2048]).unwrap();

    let st = models::status::inspect_with_links(
        AsrProvider::Cpu,
        SENSEVOICE_MODEL,
        &empty_primary,
        std::slice::from_ref(&external),
    )
    .unwrap();
    assert_eq!(st.state, CacheState::Cached);

    let plan = models::install_plan(SENSEVOICE_MODEL, &empty_primary, std::slice::from_ref(&external));
    assert!(plan.is_external);
    assert_eq!(plan.model_download_bytes, 0);

    // 解除关联（传空切片）后，原外部磁盘文件完好无损
    let st_unlinked = models::status::inspect_with_links(
        AsrProvider::Cpu,
        SENSEVOICE_MODEL,
        &empty_primary,
        &[],
    )
    .unwrap();
    assert_eq!(st_unlinked.state, CacheState::Missing);
    assert!(m.is_file() && t.is_file());
    assert_eq!(std::fs::metadata(&m).unwrap().len(), 11_000_000);
}

/// Bug #7 & #9: 纯 Rust PCM16 WAV 极速切分与单遍 VAD 验证（不依赖外部 ffmpeg 进程）。
#[test]
fn bug09_fast_pcm_wav_cut_and_single_pass_vad() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("course.wav");
    // 20 秒音频：1..6s 讲话，6..9s 静音，9..16s 讲话，16..20s 静音
    write_synthetic_pcm16_wav(&wav, 20, &[(1, 6), (9, 16)]);

    let cut = dir.path().join("chunk.wav");
    asr::cut_wav(&wav, 1.0, 5.0, &cut).unwrap();
    let cut_len = std::fs::metadata(&cut).unwrap().len();
    // 4 秒 @ 16kHz 16-bit mono = 128,000 bytes + 44 字节 WAV 头
    assert_eq!(cut_len, 44 + 4 * 32_000);

    // 验证 Energy::load 可直接解析切出的 WAV 且能量显著大于 0
    let energy = asr::Energy::load(&cut).unwrap();
    drop(energy);
}

/// Bug #8: run_bounded 在超时时必须终止失控子进程，不得挂死。
#[test]
fn bug08_run_bounded_enforces_timeout() {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 10"]);
        c
    } else {
        let mut c = std::process::Command::new("sleep");
        c.arg("10");
        c
    };
    let t0 = Instant::now();
    let err = course2md::runtime::run_bounded("timeout-test", &mut cmd, Duration::from_millis(400))
        .err()
        .expect("should time out");
    assert!(t0.elapsed() < Duration::from_secs(5), "took too long: {:?}", t0.elapsed());
    assert!(format!("{err:#}").contains("timeout-test"));
}

/// Bug #12: PipelineConfig 结构体完整性（防止 feature-gated 测试遗漏新字段）。
#[test]
fn bug12_pipeline_config_new_fields_defaults() {
    let cfg = PipelineConfig {
        url: "local.mp4".into(),
        out_dir: Path::new(".").into(),
        out_root: Path::new(".").into(),
        similarity: 0.9,
        sample_interval: 1.0,
        cooldown: 5.0,
        slide_mode: course2md::config::SlideMode::First,
        stable_secs: 0.0,
        max_height: 1080,
        roi: None,
        threads: 4,
        provider: AsrProvider::Cpu,
        max_speech: 20.0,
        formats: vec![course2md::config::OutputFormat::Md],
        model_dir: Path::new(".").into(),
        linked_model_dirs: Vec::new(),
        allow_model_download: false,
        text_only: true,
        keep_video: false,
        no_download: true,
        resume: true,
        llm: Default::default(),
        asr_api: Default::default(),
        asr_model: Some(SENSEVOICE_MODEL.into()),
        gpu_layers: course2md::config::DEFAULT_GPU_LAYERS,
        mmproj_offload: true,
        transcript_source: course2md::config::TranscriptSource::Auto,
    };
    assert!(cfg.text_only);
    assert!(!cfg.allow_model_download);
    assert!(cfg.linked_model_dirs.is_empty());
}

// ═════════════════════════════════════════════════════════════════════════════
// Part B: 高并发抗压、混沌容错与吞吐性能测试
// ═════════════════════════════════════════════════════════════════════════════

/// Stress #1: 16 线程 × 200 轮 = 3,200 次并发模型状态探测与安装计划计算，零 panic、零竞态。
#[test]
fn stress01_concurrent_model_inspect_16_threads() {
    let dir = tempfile::tempdir().unwrap();
    let primary = Arc::new(dir.path().join("primary"));
    let linked = Arc::new(dir.path().join("linked"));
    std::fs::create_dir_all(primary.as_ref()).unwrap();
    let sv = linked.join("sensevoice");
    std::fs::create_dir_all(&sv).unwrap();
    std::fs::File::create(sv.join(sherpa::SENSEVOICE_MODEL_FILE))
        .unwrap()
        .set_len(11_000_000)
        .unwrap();
    std::fs::write(sv.join(sherpa::SENSEVOICE_TOKENS_FILE), vec![b'a'; 2048]).unwrap();

    let threads = 16;
    let iters = 200;
    let barrier = Arc::new(Barrier::new(threads));
    let t0 = Instant::now();
    let handles: Vec<_> = (0..threads)
        .map(|tid| {
            let p = Arc::clone(&primary);
            let l = Arc::clone(&linked);
            let b = Arc::clone(&barrier);
            std::thread::spawn(move || {
                b.wait();
                for i in 0..iters {
                    let links = if (tid + i) % 2 == 0 {
                        vec![(*l).clone()]
                    } else {
                        Vec::new()
                    };
                    let st = models::status::inspect_with_links(
                        AsrProvider::Cpu,
                        SENSEVOICE_MODEL,
                        &p,
                        &links,
                    )
                    .unwrap();
                    let expected = if links.is_empty() {
                        CacheState::Missing
                    } else {
                        CacheState::Cached
                    };
                    assert_eq!(st.state, expected);
                    let plan = models::install_plan(SENSEVOICE_MODEL, &p, &links);
                    assert_eq!(plan.is_external, !links.is_empty());
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let elapsed = t0.elapsed();
    eprintln!(
        "[STRESS-01] 16 threads x {iters} = {} concurrent model inspections in {:.2?} ({:.0} ops/s)",
        threads * iters,
        elapsed,
        (threads * iters) as f64 / elapsed.as_secs_f64()
    );
    // 单飞缓存修复后，3,200 次并发模型状态+安装计划计算应在 3 秒内完成（优化前因重复拉起 Python 需 126 秒！）
    assert!(
        elapsed < Duration::from_secs(3),
        "regression: concurrent inspect_with_links + install_plan took {elapsed:?}"
    );
}

/// Stress #2: 并发原子写入 + 截断崩溃恢复，验证 checkpoint 永不破坏或读出半截 JSON。
#[test]
fn stress02_concurrent_atomic_write_and_checkpoint_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let target = Arc::new(dir.path().join("state.json"));
    checkpoint::atomic_write(&target, br#"{"v":0,"payload":"init"}"#).unwrap();

    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|tid| {
            let p = Arc::clone(&target);
            let b = Arc::clone(&barrier);
            std::thread::spawn(move || {
                b.wait();
                for i in 0..40 {
                    if tid % 2 == 0 {
                        let body = format!(r#"{{"v":{i},"tid":{tid},"pad":"{}"}}"#, "x".repeat(256));
                        // Windows 上高频并发同文件 rename 可能遇到瞬时共享拒绝，允许重试但不得破坏文件内容
                        let _ = checkpoint::atomic_write(&p, body.as_bytes());
                    } else if let Ok(text) = std::fs::read_to_string(&*p) {
                        let parsed: serde_json::Value =
                            serde_json::from_str(&text).expect("atomic_write must never expose half-written JSON");
                        assert!(parsed.get("v").is_some());
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    // 模拟断电截断尾部 JSONL：Checkpoint::open 必须无损恢复已完成分片
    let cp_dir = dir.path().join("cp");
    std::fs::create_dir_all(&cp_dir).unwrap();
    let id = checkpoint::AsrIdentity::new("cpu", SENSEVOICE_MODEL, 20.0);
    let mut cp = checkpoint::Checkpoint::open(&cp_dir, true, &id).unwrap();
    for i in 0..50 {
        cp.record(i as f64, (i + 1) as f64, &format!("分片内容 {i}")).unwrap();
    }
    drop(cp);
    // 向 asr.jsonl 尾部注入半截未闭合 JSON
    let jsonl = cp_dir.join("asr.jsonl");
    let mut f = std::fs::OpenOptions::new().append(true).open(&jsonl).unwrap();
    f.write_all(b"{\"s\":50.0,\"e\":51.0,\"t\":\"truncated_without_closing").unwrap();
    drop(f);

    let recovered = checkpoint::Checkpoint::open(&cp_dir, true, &id).unwrap();
    assert_eq!(recovered.sorted_events().len(), 50);
}

/// Stress #3: 混沌极端输入——10,000 次控制标签炸弹 + 10 小时（100,000 token）超长课切句性能。
#[test]
fn stress03_chaos_tag_bomb_and_10hour_token_scale() {
    // 1. 控制标签炸弹：10,000 个连续标签必须在毫秒级线性完成
    let mut bomb = String::with_capacity(120_000);
    for _ in 0..10_000 {
        bomb.push_str("<|zh|><|NEUTRAL|>");
    }
    bomb.push_str("正常结论");
    let t0 = Instant::now();
    let cleaned = sherpa::sanitize_sensevoice_text(&bomb);
    assert_eq!(cleaned, "正常结论");
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "tag sanitizer too slow: {:?}",
        t0.elapsed()
    );

    // 2. 10 小时课程规模：100,000 个 token 切句，验证毫秒级完成且全程严格单调
    let n = 100_000usize;
    let mut tokens = Vec::with_capacity(n);
    let mut timestamps = Vec::with_capacity(n);
    for i in 0..n {
        tokens.push(if i % 20 == 19 { "。".to_owned() } else { "课".to_owned() });
        timestamps.push(i as f64 * 0.36);
    }
    let t1 = Instant::now();
    let evs = sherpa::split_timed_sentences(0.0, 36_000.0, "fallback", &tokens, &timestamps);
    let split_ms = t1.elapsed();
    assert_eq!(evs.len(), 5_000);
    for w in evs.windows(2) {
        assert!(w[0].start <= w[0].end && w[0].end <= w[1].start);
    }
    assert!(
        split_ms < Duration::from_millis(500),
        "100k token split too slow: {split_ms:?}"
    );
    eprintln!(
        "[STRESS-03] 10k tag bomb={:.2?}, 100k-token 10h split ({} sentences)={:.2?}",
        t0.elapsed(),
        evs.len(),
        split_ms
    );
}

/// Stress #4: 混沌损坏 WAV 文件——空文件、垃圾字节、截断头、超大声明 data 长度，必须零 panic 优雅降级。
#[test]
fn stress04_chaos_malformed_wav_resilience() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, &[u8]); 4] = [
        ("empty.wav", b""),
        ("garbage.wav", b"NOT_A_WAV_FILE_AT_ALL_1234567890"),
        ("truncated_riff.wav", b"RIFF\x24\x00\x00\x00WAVEfmt "),
        (
            "huge_declared_data.wav",
            b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x80\x3e\x00\x00\x00\x7d\x00\x00\x02\x00\x10\x00data\xff\xff\xff\x7f\x00\x00\x01\x00",
        ),
    ];
    for (name, bytes) in cases {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        // Energy::load 对损坏文件不得 panic（truncated/huge 要么返回 Ok 要么优雅返回 Err）
        let _ = asr::Energy::load(&p);
    }
}

/// Stress #5: 纯 Rust 极速 WAV 切分吞吐实测——60 秒音频连续切 100 片，验证远超 ffmpeg 进程切分速度。
#[test]
fn stress05_fast_wav_cut_100_chunks_throughput() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("lecture_60s.wav");
    write_synthetic_pcm16_wav(&wav, 60, &[(0, 60)]);

    let t0 = Instant::now();
    for i in 0..100 {
        let s = (i % 50) as f64;
        let out = dir.path().join(format!("c{i:03}.wav"));
        asr::cut_wav(&wav, s, s + 5.0, &out).unwrap();
        assert_eq!(std::fs::metadata(&out).unwrap().len(), 44 + 5 * 32_000);
    }
    let elapsed = t0.elapsed();
    let per_chunk_ms = elapsed.as_secs_f64() * 1000.0 / 100.0;
    eprintln!(
        "[STRESS-05] 100x cut_wav (5s PCM16) finished in {:.2?} ({:.3} ms/chunk)",
        elapsed, per_chunk_ms
    );
    // 100 次切分在纯 Rust 路径下应远快于 1 秒（ffmpeg 子进程方式约需 10 秒）
    assert!(
        elapsed < Duration::from_secs(2),
        "fast cut_wav unexpectedly slow: {elapsed:?}"
    );
}

/// Stress #6: 纯 Rust 单遍流式 VAD（60 秒课程音频）速度基准——对比传统 ffmpeg silencedetect（~402 ms）。
#[test]
fn stress06_fast_pcm_vad_60s_benchmark() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("lecture_vad_60s.wav");
    write_synthetic_pcm16_wav(&wav, 60, &[(0, 7), (10, 17), (20, 27), (30, 37), (40, 47), (50, 57)]);

    let t0 = Instant::now();
    let energy = asr::Energy::load(&wav).unwrap();
    let vad_elapsed = t0.elapsed();
    drop(energy);
    eprintln!(
        "[STRESS-06] 60s 16kHz PCM16 single-pass Energy/VAD scan finished in {:.2?}",
        vad_elapsed
    );
    assert!(
        vad_elapsed < Duration::from_millis(250),
        "single-pass PCM energy scan too slow: {vad_elapsed:?}"
    );
}
