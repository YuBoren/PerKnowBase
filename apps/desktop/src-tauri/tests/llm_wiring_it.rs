//! W3-B1 接线测试：`resolve_llm` 走 `AppSettings.llm` + `SecretProvider`（内存凭据库）。
//!
//! 验证：
//! - `llm.enabled=true` 且未存密钥 → 网关为 `None`（不偷偷读环境变量）；
//! - `set_llm_secret` 后 → 网关可用，`probe` 请求携带该密钥；
//! - 清除密钥后 → 再次变为未配置，且不残留旧密钥。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use perknow_contracts::{AppSettingsPatch, LlmCfg, LlmProvider, LlmSettingsPatch};
use perknow_core::NoopEventSink;
use perknow_desktop_lib::services::resolve_llm;
use perknow_settings::{MemorySecretStore, SettingsService, SettingsServiceImpl};
use perknow_storage::{AppRepo, SqliteAppRepo};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pke-llm-wiring-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dirs");
    dir
}

/// 极简 mock：接受 1 次 `GET /models`，记录请求文本并回 200。
fn start_models_mock() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let addr = listener.local_addr().expect("addr");
    let captured = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut buffer = vec![0u8; 4096];
            if let Ok(read) = stream.read(&mut buffer) {
                sink.lock()
                    .expect("lock")
                    .push(String::from_utf8_lossy(&buffer[..read]).into_owned());
            }
            let body = r#"{"data":[{"id":"deepseek-chat"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    });
    (format!("http://{addr}"), captured)
}

#[tokio::test(flavor = "current_thread")]
async fn resolve_llm_uses_settings_and_secret_provider() {
    let dir = temp_dir("settings");
    let repo: Arc<dyn AppRepo> =
        Arc::new(SqliteAppRepo::open(&dir.join("app.sqlite3")).expect("app repo"));
    let settings = Arc::new(
        SettingsServiceImpl::new(repo, dir.join("kbs"), Arc::new(NoopEventSink))
            .with_secret_store(Arc::new(MemorySecretStore::new())),
    );

    let (base_url, captured) = start_models_mock();
    settings
        .update_app(AppSettingsPatch {
            llm: Some(LlmSettingsPatch {
                cfg: Some(LlmCfg {
                    provider: LlmProvider::OpenAiCompat,
                    base_url: base_url.clone(),
                    model: "deepseek-chat".to_owned(),
                    timeout_ms: 5_000,
                    max_tokens: None,
                    has_key: false,
                }),
                enabled: Some(true),
            }),
            ..AppSettingsPatch::default()
        })
        .await
        .expect("enable llm in settings");

    // enabled=true 但未存密钥 → 不配置（不回退环境变量）
    let (gateway, cfg) = resolve_llm(&settings)
        .await
        .expect("resolve without secret");
    assert!(
        gateway.is_none(),
        "enabled without stored secret must stay unconfigured"
    );
    assert!(!cfg.has_key);
    assert!(captured.lock().expect("lock").is_empty());

    // 写入密钥 → 网关可用，探测请求携带该密钥（由 SecretProvider 实时读取）
    settings
        .set_llm_secret("openai_compat", "sk-wiring-test")
        .await
        .expect("set secret");
    let (gateway, cfg) = resolve_llm(&settings).await.expect("resolve with secret");
    assert!(cfg.has_key);
    let gateway = gateway.expect("gateway configured");
    let probe = gateway.probe(&cfg).await.expect("probe");
    assert!(probe.ok);
    {
        let requests = captured.lock().expect("lock");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].contains("GET /models"));
        assert!(
            requests[0].contains("Bearer sk-wiring-test"),
            "probe must use the key from SecretProvider"
        );
    }

    // 清除密钥 → 返回未配置
    settings
        .set_llm_secret("openai_compat", "")
        .await
        .expect("clear secret");
    let (gateway, cfg) = resolve_llm(&settings).await.expect("resolve after clear");
    assert!(gateway.is_none());
    assert!(!cfg.has_key);

    let _ = std::fs::remove_dir_all(&dir);
}
