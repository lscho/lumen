use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::storage::credentials::CredentialStore;
use crate::studio::generation::GenerationBatch;
use crate::studio::generation::GenerationSlotState;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::io::Read;
use std::io::Write;
use std::net::SocketAddr;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

/// 可观测并发度、可按闸门逐个放行的本地假生图服务。
struct MockImageServer {
    addr: SocketAddr,
    state: Arc<ServerState>,
}

struct ServerState {
    active: AtomicUsize,
    max_active: AtomicUsize,
    requests: AtomicUsize,
    arrived: AtomicUsize,
    release: Mutex<usize>,
    release_cv: Condvar,
    bodies: Mutex<Vec<String>>,
    gated: bool,
}

impl MockImageServer {
    fn start(expected_requests: usize, gated: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock image server");
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(ServerState {
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            requests: AtomicUsize::new(0),
            arrived: AtomicUsize::new(0),
            release: Mutex::new(0),
            release_cv: Condvar::new(),
            bodies: Mutex::new(Vec::new()),
            gated,
        });
        let png_base64 = BASE64.encode(storage_test_png_bytes());
        let response_body = format!(r#"{{"data":[{{"b64_json":"{png_base64}"}}]}}"#);
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            for _ in 0..expected_requests {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let state = Arc::clone(&shared);
                let body = response_body.clone();
                thread::spawn(move || handle_mock_connection(stream, state, &body));
            }
        });
        Self { addr, state }
    }

    fn release(&self, count: usize) {
        let mut released = self.state.release.lock().unwrap();
        *released += count;
        self.state.release_cv.notify_all();
    }

    fn max_active(&self) -> usize {
        self.state.max_active.load(Ordering::SeqCst)
    }

    fn requests(&self) -> usize {
        self.state.requests.load(Ordering::SeqCst)
    }
}

fn handle_mock_connection(mut stream: std::net::TcpStream, state: Arc<ServerState>, body: &str) {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut raw = Vec::new();
    let mut buffer = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                raw.extend_from_slice(&buffer[..read]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&raw[..pos]).to_ascii_lowercase();
                    for line in headers.lines() {
                        if let Some((name, value)) = line.split_once(':')
                            && name.trim() == "content-length"
                        {
                            content_length = value.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && raw.len() >= end + content_length
                {
                    break;
                }
            }
        }
    }
    if let Some(end) = header_end
        && raw.len() > end
    {
        state
            .bodies
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(&raw[end..]).to_string());
    }
    let arrival = state.arrived.fetch_add(1, Ordering::SeqCst);
    let active = state.active.fetch_add(1, Ordering::SeqCst) + 1;
    state.max_active.fetch_max(active, Ordering::SeqCst);
    let serial = state.requests.fetch_add(1, Ordering::SeqCst);
    let _ = serial;
    if state.gated {
        let mut released = state.release.lock().unwrap();
        while *released <= arrival {
            released = state.release_cv.wait(released).unwrap();
        }
    }
    // 留出重叠窗口，使并发请求同时在途可被最大并发统计观测到。
    thread::sleep(Duration::from_millis(150));
    state.active.fetch_sub(1, Ordering::SeqCst);
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn concurrent_channel(id: &str, base_url: String, max_concurrency: usize) -> Channel {
    Channel {
        id: id.into(),
        name: "并发接口".into(),
        kind: "OpenAI 兼容".into(),
        base_url,
        model: "gpt-image-1".into(),
        models: vec!["gpt-image-1".into()],
        enabled: true,
        protocol: "openai_compatible".into(),
        granularities: vec!["1K".into()],
        max_concurrency,
    }
}

fn slot_counts(batch: &GenerationBatch) -> (usize, usize, usize, usize) {
    let mut running = 0;
    let mut queued = 0;
    let mut ready = 0;
    let mut failed = 0;
    for slot in &batch.slots {
        match slot.state {
            GenerationSlotState::Running => running += 1,
            GenerationSlotState::Queued => queued += 1,
            GenerationSlotState::Ready { .. } => ready += 1,
            GenerationSlotState::Failed(_) => failed += 1,
        }
    }
    (running, queued, ready, failed)
}

fn wait_batch_finished(app: &mut crate::app::state::Workbench) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.generation_busy && Instant::now() < deadline {
        app.poll_generation();
        thread::sleep(Duration::from_millis(10));
    }
    app.poll_generation();
    assert!(!app.generation_busy, "并发生图批次应在超时前完成");
}

fn studio_setup(app: &mut crate::app::state::Workbench, channel: Channel, quantity: &str) {
    CredentialStore::set(&channel.id, "sk-concurrency-test").unwrap();
    app.store.state.channels = vec![channel.clone()];
    app.channel = channel.name.clone();
    app.model = channel.default_model();
    app.page = Page::Studio;
    app.generation_mode = 0;
    app.prompt = "并发生成测试".into();
    app.quantity = "自定义".into();
    app.custom_quantity = quantity.into();
}

#[test]
fn concurrent_generation_respects_channel_and_global_limits() {
    let server = MockImageServer::start(5, false);
    let root = std::env::temp_dir().join(format!("lumen-concurrency-{}", uuid::Uuid::new_v4()));
    let mut app = crate::app::state::Workbench::new(root.clone());
    let channel = concurrent_channel("conc-a", format!("http://{}/v1", server.addr), 2);
    studio_setup(&mut app, channel.clone(), "5");
    // 全局上限 4，但接口最大并发 2：实际并发取较小值 2。
    app.set_generation_concurrency(4);

    app.start_generation_with_options(None, None, Some(channel), None);
    assert!(app.generation_busy, "启动后应进入生成中状态");
    let (running, queued, ready, failed) = slot_counts(app.generation_batch.as_ref().unwrap());
    assert_eq!((running, queued, ready, failed), (2, 3, 0, 0));
    assert_eq!(app.generation_batch.as_ref().unwrap().limit, 2);

    wait_batch_finished(&mut app);
    assert_eq!(server.requests(), 5, "5 张应拆成 5 个单张请求并发执行");
    assert_eq!(server.max_active(), 2, "实际并发不得超过接口最大并发 2");
    assert_eq!(app.studio_paths.len(), 5);
    assert_eq!(app.studio_bitmaps.len(), 5);
    assert_eq!(app.db.load_history("", "全部").len(), 1);
    assert!(app.generation_batch.is_none());
    assert!(
        app.generation_status
            .as_deref()
            .unwrap_or_default()
            .contains("生成并保存 5 张")
    );
    let bodies = server.state.bodies.lock().unwrap().clone();
    assert_eq!(bodies.len(), 5);
    assert!(
        bodies.iter().all(|body| {
            serde_json::from_str::<serde_json::Value>(body)
                .map(|value| value.get("n").and_then(|n| n.as_u64()) == Some(1))
                .unwrap_or(false)
        }),
        "每张图片应各自发起 n=1 的单张请求：{bodies:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn channel_max_concurrency_caps_single_request_serial_execution() {
    let server = MockImageServer::start(2, false);
    let root = std::env::temp_dir().join(format!("lumen-concurrency-{}", uuid::Uuid::new_v4()));
    let mut app = crate::app::state::Workbench::new(root.clone());
    let channel = concurrent_channel("conc-b", format!("http://{}/v1", server.addr), 1);
    studio_setup(&mut app, channel.clone(), "2");
    app.set_generation_concurrency(5);

    app.start_generation_with_options(None, None, Some(channel), None);
    let batch = app.generation_batch.as_ref().unwrap();
    assert_eq!(batch.limit, 1);
    let (running, queued, _, _) = slot_counts(batch);
    assert_eq!((running, queued), (1, 1));

    wait_batch_finished(&mut app);
    assert_eq!(server.requests(), 2);
    assert_eq!(server.max_active(), 1, "接口最大并发为 1 时必须串行");
    assert_eq!(app.studio_paths.len(), 2);
    let _ = std::fs::remove_dir_all(&root);
}

fn count_nodes_with_label_prefix(ctx: &cpui::Context, prefix: &str) -> usize {
    ctx.accessibility()
        .nodes
        .iter()
        .filter(|(_, node)| node.label().is_some_and(|label| label.starts_with(prefix)))
        .count()
}

#[test]
fn studio_placeholders_show_generating_and_waiting_states_until_results_arrive() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let server = MockImageServer::start(4, true);
    let channel = concurrent_channel("conc-ui", format!("http://{}/v1", server.addr), 2);
    studio_setup(&mut test.app, channel, "4");
    test.app.set_generation_concurrency(2);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.studio_paths.is_empty());

    // 点击「生成 4 张图片」：并发上限 2，应立刻出现 2 张「生成中」与 2 张「等待中」占位。
    test.click_label(main, "生成 4 张图片");
    test.frame();
    assert!(test.app.generation_busy);
    assert_eq!(
        test.matching_points(main, "生成中").len(),
        2,
        "并发 2 时应显示 2 张生成中占位"
    );
    assert_eq!(
        test.matching_points(main, "等待中").len(),
        2,
        "超出并发的 2 张应显示等待中占位"
    );
    assert_eq!(
        count_nodes_with_label_prefix(test.win_ctx(main), "生成结果变体"),
        0,
        "尚无完成结果时不应出现已完成的图片"
    );

    // 放行第一张：完成的那张直接显示图片，同时补位启动一个等待任务。
    server.release(1);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        test.frame();
        let settled = test
            .app
            .generation_batch
            .as_ref()
            .map(slot_counts)
            .unwrap_or((0, 0, 0, 0));
        if settled.2 == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "第一张结果应在超时前完成");
        thread::sleep(Duration::from_millis(20));
    }
    test.frame();
    assert_eq!(test.matching_points(main, "已完成").len(), 0);
    assert_eq!(
        test.matching_points(main, "生成中").len(),
        2,
        "放行 1 张后仍应有 2 张在途（1 张原有 + 1 张补位）"
    );
    assert_eq!(test.matching_points(main, "等待中").len(), 1);
    assert_eq!(
        count_nodes_with_label_prefix(test.win_ctx(main), "生成结果变体"),
        1,
        "已完成的槽位应直接展示生成的图片"
    );

    // 放行剩余任务：全部完成后占位消失，结果批次落盘并展示结果卡片。
    server.release(4);
    let deadline = Instant::now() + Duration::from_secs(15);
    while test.app.generation_busy && Instant::now() < deadline {
        test.frame();
        thread::sleep(Duration::from_millis(20));
    }
    test.frame();
    assert!(!test.app.generation_busy);
    assert_eq!(test.app.studio_paths.len(), 4);
    assert_eq!(test.app.studio_bitmaps.len(), 4);
    assert_eq!(server.requests(), 4);
    assert!(server.max_active() <= 2);
    assert!(
        test.matching_points(main, "生成中").is_empty(),
        "完成后不应残留生成中占位"
    );
    assert!(test.matching_points(main, "等待中").is_empty());
    assert_eq!(
        count_nodes_with_label_prefix(test.win_ctx(main), "生成结果变体"),
        4
    );
    assert!(
        test.app
            .generation_status
            .as_deref()
            .unwrap_or_default()
            .contains("生成并保存 4 张")
    );
}

#[test]
fn partial_failures_keep_successes_and_report_failed_count() {
    // 1 张成功、2 张失败的场景：用一个只会接受 2 个连接后拒绝其余连接的本地服务模拟部分失败。
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind partial mock server");
    let addr = listener.local_addr().unwrap();
    let png_base64 = BASE64.encode(storage_test_png_bytes());
    let body = format!(r#"{{"data":[{{"b64_json":"{png_base64}"}}]}}"#);
    thread::spawn(move || {
        for index in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let body = body.clone();
            thread::spawn(move || {
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let response = if index == 0 {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                } else {
                    let error = r#"{"error":{"message":"rate limited"}}"#;
                    format!(
                        "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{error}",
                        error.len()
                    )
                };
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    let root = std::env::temp_dir().join(format!("lumen-concurrency-{}", uuid::Uuid::new_v4()));
    let mut app = crate::app::state::Workbench::new(root.clone());
    let channel = concurrent_channel("conc-partial", format!("http://{addr}/v1"), 3);
    studio_setup(&mut app, channel.clone(), "3");

    app.start_generation_with_options(None, None, Some(channel), None);
    wait_batch_finished(&mut app);
    assert_eq!(app.studio_paths.len(), 1, "成功的那张应正常保存");
    assert!(
        app.generation_status
            .as_deref()
            .unwrap_or_default()
            .contains("2 张失败"),
        "状态应提示失败数量：{:?}",
        app.generation_status
    );
    let _ = std::fs::remove_dir_all(&root);
}
