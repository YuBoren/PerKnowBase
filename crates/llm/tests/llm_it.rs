//! LLM 网关测试（`crates/llm`）。
//!
//! - 本地 mock（`std::net::TcpListener`）验证协议解析、错误映射、重试与密钥脱敏，CI 可跑；
//! - 真实 DeepSeek 用例只在设置了 `PKE_LLM_BASE_URL` / `PKE_LLM_MODEL` / `PKE_LLM_API_KEY`
//!   时运行（本机 `E:/dev/llm.env`），未设置时打印 `[skip]` 跳过；**密钥不入库、不打印**。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use perknow_contracts::{
    ErrorCode, FinishReason, LlmCfg, LlmMessage, LlmProvider, LlmRequest, LlmRole,
};
use perknow_llm::{LlmGateway, OpenAiCompatGateway};

struct MockReply {
    status: u16,
    body: String,
    delay: Duration,
}

fn reply(status: u16, body: &str) -> MockReply {
    MockReply {
        status,
        body: body.to_owned(),
        delay: Duration::ZERO,
    }
}

fn start_mock(replies: Vec<MockReply>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let addr = listener.local_addr().expect("addr");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&requests);
    thread::spawn(move || {
        let _ = listener.set_nonblocking(true);
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut index = 0;
        while index < replies.len() && Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                    if let Some(request) = read_request(&mut stream) {
                        if let Ok(mut guard) = captured.lock() {
                            guard.push(request);
                        }
                    }
                    let current = &replies[index];
                    index += 1;
                    if !current.delay.is_zero() {
                        thread::sleep(current.delay);
                    }
                    let reason = match current.status {
                        200 => "OK",
                        400 => "Bad Request",
                        401 => "Unauthorized",
                        429 => "Too Many Requests",
                        _ => "Error",
                    };
                    let response = format!(
                        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        current.status,
                        reason,
                        current.body.len(),
                        current.body
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });
    (format!("http://{addr}"), requests)
}

fn read_request(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if header_end.is_none() {
                    if let Some(position) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(position + 4);
                        let head = String::from_utf8_lossy(&buffer[..position]);
                        for line in head.lines() {
                            let lower = line.to_ascii_lowercase();
                            if let Some(value) = lower.strip_prefix("content-length:") {
                                content_length = value.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    if buffer.len() >= end + content_length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    if buffer.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&buffer).into_owned())
    }
}

fn cfg_for(base_url: &str) -> LlmCfg {
    LlmCfg {
        provider: LlmProvider::OpenaiCompat,
        base_url: base_url.to_owned(),
        model: "deepseek-chat".to_owned(),
        timeout_ms: 5_000,
        max_tokens: None,
        has_key: true,
    }
}

fn request() -> LlmRequest {
    LlmRequest {
        model: "deepseek-chat".to_owned(),
        messages: vec![
            LlmMessage {
                role: LlmRole::System,
                content: "be brief".to_owned(),
            },
            LlmMessage {
                role: LlmRole::User,
                content: "hi".to_owned(),
            },
        ],
        temperature: 0.2,
        max_tokens: Some(64),
        stream: false,
        timeout_ms: 5_000,
    }
}

fn ok_body(content: &str) -> String {
    format!(
        r#"{{"id":"mock","model":"deepseek-chat","choices":[{{"index":0,"message":{{"role":"assistant","content":"{content}"}},"finish_reason":"stop"}}],"usage":{{"prompt_tokens":11,"completion_tokens":5,"total_tokens":16}}}}"#
    )
}

#[tokio::test(flavor = "current_thread")]
async fn secret_provider_is_queried_per_call_and_rotates() {
    use std::collections::HashMap;

    struct MapSecretProvider {
        secrets: Mutex<HashMap<String, String>>,
    }

    impl MapSecretProvider {
        fn new() -> Self {
            Self {
                secrets: Mutex::new(HashMap::new()),
            }
        }

        fn set(&self, provider: &str, secret: &str) {
            self.secrets
                .lock()
                .expect("lock")
                .insert(provider.to_owned(), secret.to_owned());
        }

        fn clear(&self, provider: &str) {
            self.secrets.lock().expect("lock").remove(provider);
        }
    }

    impl perknow_llm::SecretProvider for MapSecretProvider {
        fn get_llm_secret(&self, provider: &str) -> perknow_contracts::AppResult<String> {
            self.secrets
                .lock()
                .expect("lock")
                .get(provider)
                .cloned()
                .ok_or_else(|| {
                    perknow_contracts::AppError::new(
                        perknow_contracts::ErrorCode::LlmNotConfigured,
                        "no llm secret is configured for this provider",
                    )
                })
        }

        fn has_llm_secret(&self, provider: &str) -> perknow_contracts::AppResult<bool> {
            Ok(self.secrets.lock().expect("lock").contains_key(provider))
        }
    }

    let (base, requests) = start_mock(vec![
        reply(200, &ok_body("first")),
        reply(200, &ok_body("second")),
    ]);
    let cfg = cfg_for(&base);
    let provider = Arc::new(MapSecretProvider::new());
    provider.set("openai_compat", "first-key");
    let gateway = OpenAiCompatGateway::with_secret_provider(&cfg, provider.clone())
        .expect("gateway with secret provider");
    assert!(gateway.has_key());

    let first = gateway.complete(request()).await.expect("first complete");
    assert_eq!(first.content, "first");

    // 密钥在运行期轮换：同一个网关实例下一次调用应取到新密钥
    provider.set("openai_compat", "second-key");
    let second = gateway.complete(request()).await.expect("second complete");
    assert_eq!(second.content, "second");

    {
        let captured = requests.lock().expect("requests");
        assert_eq!(captured.len(), 2);
        assert!(captured[0].contains("Bearer first-key"));
        assert!(captured[1].contains("Bearer second-key"));
        assert!(!captured[0].contains("second-key"));
    }

    // 清除密钥 → LLM_NOT_CONFIGURED，且 has_key 实时变 false
    provider.clear("openai_compat");
    assert!(!gateway.has_key());
    let error = gateway
        .complete(request())
        .await
        .expect_err("missing secret");
    assert_eq!(error.code, ErrorCode::LlmNotConfigured);
    assert!(!error.message.contains("first-key"));
}

#[tokio::test(flavor = "current_thread")]
async fn complete_parses_openai_compatible_response() {
    let (base, requests) = start_mock(vec![reply(200, &ok_body("hello [1]"))]);
    let gateway = OpenAiCompatGateway::new(&cfg_for(&base), "unit-test-key").expect("gateway");
    assert!(gateway.has_key());
    let response = gateway.complete(request()).await.expect("complete");
    assert_eq!(response.content, "hello [1]");
    assert_eq!(response.model, "deepseek-chat");
    assert_eq!(response.finish_reason, FinishReason::Stop);
    let usage = response.usage.expect("usage");
    assert_eq!(usage.total_tokens, 16);
    assert!(response.elapsed_ms < 5_000);

    let captured = requests.lock().expect("requests");
    assert_eq!(captured.len(), 1);
    let req = &captured[0];
    assert!(req.starts_with("POST /chat/completions HTTP/1.1"));
    let lower = req.to_ascii_lowercase();
    assert!(lower.contains("authorization: bearer unit-test-key"));
    assert!(req.contains("\"model\":\"deepseek-chat\""));
    assert!(req.contains("\"stream\":false"));
    assert!(req.contains("\"max_tokens\":64"));
    assert!(req.contains("\"role\":\"system\""));
    assert!(req.contains("\"role\":\"user\""));
}

#[tokio::test(flavor = "current_thread")]
async fn auth_failure_is_not_retried() {
    let (base, requests) = start_mock(vec![reply(
        401,
        r#"{"error":{"message":"Authentication Fails, invalid api key"}}"#,
    )]);
    let gateway = OpenAiCompatGateway::new(&cfg_for(&base), "unit-test-key").expect("gateway");
    let error = gateway.complete(request()).await.expect_err("must fail");
    assert_eq!(error.code, ErrorCode::LlmAuthFailed);
    assert!(!error.message.contains("unit-test-key"));
    thread::sleep(Duration::from_millis(100));
    assert_eq!(requests.lock().expect("requests").len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn rate_limit_retries_then_succeeds() {
    let (base, requests) = start_mock(vec![
        reply(429, r#"{"error":{"message":"Too Many Requests"}}"#),
        reply(200, &ok_body("ok after retry")),
    ]);
    let gateway = OpenAiCompatGateway::new(&cfg_for(&base), "unit-test-key").expect("gateway");
    let response = gateway.complete(request()).await.expect("retry succeeds");
    assert_eq!(response.content, "ok after retry");
    assert_eq!(requests.lock().expect("requests").len(), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn timeout_maps_to_llm_timeout_after_retries() {
    let slow = || MockReply {
        status: 200,
        body: ok_body("late"),
        delay: Duration::from_millis(400),
    };
    let (base, requests) = start_mock(vec![slow(), slow(), slow(), slow()]);
    let mut cfg = cfg_for(&base);
    cfg.timeout_ms = 60;
    let gateway = OpenAiCompatGateway::new(&cfg, "unit-test-key").expect("gateway");
    let mut req = request();
    req.timeout_ms = 60;
    let error = gateway.complete(req).await.expect_err("must time out");
    assert_eq!(error.code, ErrorCode::LlmTimeout);
    // 1 次首调 + 3 次退避重试
    assert_eq!(requests.lock().expect("requests").len(), 4);
}

#[tokio::test(flavor = "current_thread")]
async fn malformed_response_maps_to_response_invalid() {
    let (base, _requests) = start_mock(vec![reply(200, "not-json")]);
    let gateway = OpenAiCompatGateway::new(&cfg_for(&base), "unit-test-key").expect("gateway");
    let error = gateway.complete(request()).await.expect_err("must fail");
    assert_eq!(error.code, ErrorCode::LlmResponseInvalid);
}

#[tokio::test(flavor = "current_thread")]
async fn provider_error_echoing_key_is_redacted() {
    let (base, _requests) = start_mock(vec![reply(
        400,
        r#"{"error":{"message":"bad request for key unit-test-key"}}"#,
    )]);
    let gateway = OpenAiCompatGateway::new(&cfg_for(&base), "unit-test-key").expect("gateway");
    let error = gateway.complete(request()).await.expect_err("must fail");
    assert_eq!(error.code, ErrorCode::LlmResponseInvalid);
    assert!(
        !error.message.contains("unit-test-key"),
        "message: {}",
        error.message
    );
    assert!(error.message.contains("[redacted]"));
}

#[tokio::test(flavor = "current_thread")]
async fn probe_hits_models_endpoint() {
    let (base, requests) = start_mock(vec![reply(
        200,
        r#"{"object":"list","data":[{"id":"deepseek-chat"},{"id":"deepseek-reasoner"}]}"#,
    )]);
    let cfg = cfg_for(&base);
    let gateway = OpenAiCompatGateway::new(&cfg, "unit-test-key").expect("gateway");
    let result = gateway.probe(&cfg).await.expect("probe ok");
    assert!(result.ok);
    assert_eq!(result.model.as_deref(), Some("deepseek-chat"));
    assert_eq!(result.error, None);
    let captured = requests.lock().expect("requests");
    assert!(captured[0].starts_with("GET /models HTTP/1.1"));
    assert!(captured[0]
        .to_ascii_lowercase()
        .contains("authorization: bearer unit-test-key"));
}

fn real_env() -> Option<(String, String, String)> {
    let base = std::env::var("PKE_LLM_BASE_URL").ok()?.trim().to_owned();
    let model = std::env::var("PKE_LLM_MODEL").ok()?.trim().to_owned();
    let key = std::env::var("PKE_LLM_API_KEY").ok()?.trim().to_owned();
    if base.is_empty() || model.is_empty() || key.is_empty() {
        None
    } else {
        Some((base, model, key))
    }
}

/// 真实 DeepSeek API：probe + 一次真实补全（密钥只从本机环境变量读取，不入库、不打印）。
#[tokio::test(flavor = "current_thread")]
async fn real_deepseek_probe_and_complete() {
    let Some((base, model, key)) = real_env() else {
        eprintln!("[skip] PKE_LLM_* not set");
        return;
    };
    let mut cfg = cfg_for(&base);
    cfg.model = model.clone();
    cfg.timeout_ms = 60_000;
    let gateway = OpenAiCompatGateway::new(&cfg, key).expect("real gateway");

    let probe = gateway.probe(&cfg).await.expect("real probe");
    assert!(probe.ok);
    println!(
        "[real] probe ok model={:?} latency_ms={}",
        probe.model, probe.latency_ms
    );

    let response = gateway
        .complete(LlmRequest {
            model: model.clone(),
            messages: vec![LlmMessage {
                role: LlmRole::User,
                content: "请只回答一句话：1+1 等于几？".to_owned(),
            }],
            temperature: 0.0,
            max_tokens: Some(64),
            stream: false,
            timeout_ms: 30_000,
        })
        .await
        .expect("real complete");
    assert!(!response.content.is_empty());
    assert!(!response.model.is_empty());
    assert!(response.elapsed_ms > 0);
    println!(
        "[real] complete ok model={} finish={:?} usage={:?} elapsed_ms={} content_len={}",
        response.model,
        response.finish_reason,
        response.usage,
        response.elapsed_ms,
        response.content.chars().count()
    );
}

/// 真实 DeepSeek API：错误 key 必须映射为 `LLM_AUTH_FAILED`，错误文本不得回显 key。
#[tokio::test(flavor = "current_thread")]
async fn real_deepseek_bad_key_maps_to_auth_failed() {
    let Some((base, model, _)) = real_env() else {
        eprintln!("[skip] PKE_LLM_* not set");
        return;
    };
    let mut cfg = cfg_for(&base);
    cfg.model = model.clone();
    cfg.timeout_ms = 30_000;
    let bogus = "invalid-key-for-auth-test";
    let gateway = OpenAiCompatGateway::new(&cfg, bogus).expect("gateway");
    let error = gateway
        .complete(LlmRequest {
            model,
            messages: vec![LlmMessage {
                role: LlmRole::User,
                content: "hi".to_owned(),
            }],
            temperature: 0.0,
            max_tokens: Some(8),
            stream: false,
            timeout_ms: 30_000,
        })
        .await
        .expect_err("bad key must fail");
    assert_eq!(error.code, ErrorCode::LlmAuthFailed);
    assert!(!error.message.contains(bogus));
    println!("[real] bad-key -> {}", error.code.as_str());
}
