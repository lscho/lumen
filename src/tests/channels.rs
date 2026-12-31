use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::app::config::default_interface_granularities;
use crate::app::window_spec::interface_form_window_id;
use crate::app::window_spec::settings_window_id;
use crate::storage::credentials::CredentialStore;
use cpui::Key;
use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[test]
fn settings_shows_interface_list_only_and_dialog_handles_granularities() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings_win = settings_window_id();
    let form_win = interface_form_window_id();
    test.app.store.state.channels.clear();
    test.app.settings_section = "接口".into();
    test.app.settings_query.clear();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(settings_win));

    // 设置窗口只展示接口列表，不再内嵌新增表单、模型编辑器或粒度勾选控件。
    assert!(
        !test
            .matching_points(settings_win, "接口列表（0）")
            .is_empty()
    );
    assert!(
        test.matching_points(settings_win, "接口名称输入")
            .is_empty()
    );
    assert!(
        test.matching_points(settings_win, "接口地址输入")
            .is_empty()
    );
    assert!(test.matching_points(settings_win, "支持粒度 1K").is_empty());

    // 点击列表右上角「添加接口」打开原生表单弹窗。
    test.click_label(settings_win, "添加接口");
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(form_win));
    assert!(test.app.editing_interface_id.is_none());
    assert_eq!(test.app.interface_granularities, vec!["1K", "2K"]);

    // 默认 OpenAI 勾选 1K/2K：点选 4K、取消 2K 与 1K（最后一项不可取消），再勾选 2K。
    for (label, expected) in [
        ("支持粒度 4K", vec!["1K", "2K", "4K"]),
        ("支持粒度 2K", vec!["1K", "4K"]),
        ("支持粒度 1K", vec!["4K"]),
        ("支持粒度 4K", vec!["4K"]),
        ("支持粒度 2K", vec!["2K", "4K"]),
    ] {
        let pt = scroll_window_to_label(&mut test, form_win, label, 600.0);
        test.click_in(form_win, pt);
        assert_eq!(test.app.interface_granularities, expected, "点击 {label}");
    }

    test.app.interface_name = "仅2K4K接口".into();
    test.app.interface_model = "gpt-image-1.5".into();
    test.app.interface_key = "sk-test-granularity".into();
    test.app.interface_url = "https://example.test/v1".into();
    test.click_label(form_win, "添加接口");
    for _ in 0..2 {
        test.frame();
    }
    assert!(!test.app.show_interface_form);
    assert!(!test.is_open(form_win));
    assert!(test.is_open(settings_win), "添加完成后父设置窗口保持打开");
    assert_eq!(test.app.store.state.channels.len(), 1);
    assert_eq!(test.app.store.state.channels[0].name, "仅2K4K接口");
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K"]
    );
    assert_eq!(test.app.channel, "仅2K4K接口");
    assert_eq!(test.app.resolution, "2K", "1K 不在勾选内，自动回退为 2K");

    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "4K");
    assert!(studio_panel_point(&test, "2K").is_some());
    assert!(studio_panel_point(&test, "4K").is_some());
    assert!(test.matching_points(cpui::Window::MAIN, "1K").is_empty());
    assert!(test.matching_points(cpui::Window::MAIN, "8K").is_empty());

    // 设置页列表本身不显示粒度开关；点击该行的「编辑接口」在弹窗中修改粒度并保存。
    assert!(test.matching_points(settings_win, "支持粒度 8K").is_empty());
    test.click_label(settings_win, "编辑接口 仅2K4K接口");
    for _ in 0..2 {
        test.frame();
    }
    let channel_id = test.app.store.state.channels[0].id.clone();
    assert!(test.is_open(form_win));
    assert_eq!(
        test.app.editing_interface_id.as_deref(),
        Some(channel_id.as_str())
    );
    assert_eq!(test.app.interface_granularities, vec!["2K", "4K"]);

    let pt = scroll_window_to_label(&mut test, form_win, "支持粒度 8K", 600.0);
    test.click_in(form_win, pt);
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K"],
        "弹窗中勾选粒度在保存前不应直接改动已保存接口"
    );
    test.click_label(form_win, "保存修改");
    for _ in 0..2 {
        test.frame();
    }
    assert!(!test.is_open(form_win));
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K", "8K"]
    );

    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "8K");
    assert!(studio_panel_point(&test, "8K").is_some());
}

#[test]
fn legacy_channel_models_migrate_and_add_form_requires_api_key() {
    let legacy: Channel = serde_json::from_value(serde_json::json!({
        "id": "legacy-1",
        "name": "旧接口",
        "kind": "OpenAI 兼容",
        "base_url": "https://example.test/v1",
        "model": "gpt-image-1",
        "enabled": true
    }))
    .unwrap();
    assert_eq!(legacy.available_models(), vec!["gpt-image-1"]);
    assert_eq!(legacy.default_model(), "gpt-image-1");
    assert_eq!(
        legacy.max_concurrency(),
        3,
        "旧配置缺少最大并发时应使用默认值 3"
    );

    let Some(mut test) = CanvasTest::new(1280.0, 860.0) else {
        return;
    };
    test.app.store.state.channels.clear();
    test.app.show_settings = true;
    test.app.open_interface_form(None);
    test.app.interface_name = "多模型接口".into();
    test.app.interface_url = "https://api.example.test/v1".into();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_models = vec!["gpt-image-1".into(), "gpt-image-1.5".into()];

    assert!(!test.app.submit_interface_form());
    assert!(test.app.store.state.channels.is_empty());
    assert!(test.app.show_interface_form, "校验失败时表单弹窗保持打开");
    assert!(
        test.app
            .interface_form_notice
            .as_deref()
            .unwrap_or("")
            .contains("API Key")
    );

    let secret = "sk-secret-upfront-only";
    test.app.interface_key = secret.into();
    assert!(test.app.submit_interface_form());
    assert!(!test.app.show_interface_form);
    assert_eq!(test.app.store.state.channels.len(), 1);
    let added = test.app.store.state.channels[0].clone();
    assert_eq!(added.models, vec!["gpt-image-1", "gpt-image-1.5"]);
    assert_eq!(added.model, "gpt-image-1");
    assert_eq!(test.app.channel, "多模型接口");
    assert_eq!(test.app.model, "gpt-image-1");
    assert!(test.app.interface_key.is_empty());
    assert_eq!(
        CredentialStore::get(&added.id).as_deref(),
        Some(secret),
        "新增接口时应立即把密钥写入凭据存储"
    );
    let persisted = fs::read_to_string(&test.app.store.path).unwrap();
    assert!(!persisted.contains(secret), "API Key 不得写入 state.json");
    assert!(persisted.contains("gpt-image-1.5"));

    // 手动输入框里未点「添加」的模型 ID，在提交时也会一并纳入多模型列表。
    test.app.open_interface_form(None);
    test.app.interface_name = "Gemini 多模型".into();
    test.app.interface_url = "https://generativelanguage.googleapis.com".into();
    test.app.interface_protocol = "gemini_native".into();
    test.app.interface_key = "sk-gemini-test".into();
    test.app.interface_model = "gemini-2.5-flash-image".into();
    assert!(test.app.submit_interface_form());
    assert_eq!(test.app.store.state.channels.len(), 2);
    assert_eq!(
        test.app.store.state.channels[1].models,
        vec!["gemini-2.5-flash-image"]
    );
}

#[test]
fn openai_fetch_button_only_selects_gpt_image_models_and_manual_add_works() {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock model server");
    let address = listener.local_addr().unwrap();
    let body = serde_json::json!({
        "data": [
            { "id": "gpt-4o" },
            { "id": "gpt-image-1" },
            { "id": "gpt-5" },
            { "id": "gpt-image-1-mini" },
            { "id": "gpt-image-1" },
            { "id": "text-embedding-3-small" }
        ]
    })
    .to_string();
    let (request_tx, request_rx) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept model request");
        stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    bytes.extend_from_slice(&buffer[..read]);
                    if bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        let _ = request_tx.send(String::from_utf8_lossy(&bytes).to_string());
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).ok();
    });

    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let form_win = interface_form_window_id();
    test.app.store.state.channels.clear();
    test.app.show_settings = true;
    test.app.settings_section = "接口".into();
    test.app.open_interface_form(None);
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_url = format!("http://{address}/v1");
    test.app.interface_key = "sk-ui-fetch-secret".into();
    for _ in 0..3 {
        test.frame();
    }

    let fetch_point = scroll_window_to_label(&mut test, form_win, "获取模型", 600.0);
    assert!(
        !test
            .matching_points(form_win, "仅保留 gpt-image")
            .is_empty()
    );
    test.click_in(form_win, fetch_point);
    for _ in 0..100 {
        test.frame();
        if !test.app.model_fetch_busy && !test.app.interface_models.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!test.app.model_fetch_busy);
    assert_eq!(
        test.app.interface_models,
        vec!["gpt-image-1", "gpt-image-1-mini"],
        "获取模型结果必须过滤文本模型并去重"
    );
    assert!(
        test.app
            .interface_form_notice
            .as_deref()
            .unwrap_or("")
            .contains("已获取 2 个")
    );

    let request = request_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("mock server received request");
    server.join().unwrap();
    assert!(request.starts_with("GET /v1/models "), "request={request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-ui-fetch-secret")
    );

    // 协议切换后清空新增表单的旧协议模型选项，Gemini 只能手动维护模型。
    let protocol_point = scroll_window_to_label(&mut test, form_win, "接口协议选择", 600.0);
    test.click_in(form_win, protocol_point);
    test.click_label(form_win, "Gemini 原生");
    test.frame();
    assert_eq!(test.app.interface_protocol, "gemini_native");
    assert!(test.app.interface_models.is_empty());
    let input_point = scroll_window_to_label(&mut test, form_win, "接口表单模型输入", 600.0);
    assert!(
        !test
            .matching_points(form_win, "获取模型")
            .iter()
            .any(|(point, clickable)| *clickable && point.1 > 20.0 && point.1 < 610.0),
        "Gemini 协议下不应显示获取模型按钮"
    );
    test.click_in(form_win, input_point);
    test.type_in(form_win, "gemini-2.5-flash-image");
    let add_point = scroll_window_to_label(&mut test, form_win, "接口表单添加模型", 600.0);
    test.click_in(form_win, add_point);
    assert_eq!(test.app.interface_models, vec!["gemini-2.5-flash-image"]);
    assert!(test.app.interface_model.is_empty());
}

#[test]
fn channel_edits_in_dialog_stage_until_save_and_discard_on_escape() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings_win = settings_window_id();
    let form_win = interface_form_window_id();
    let mut channel = multi_model_channel(
        "edit-model-channel",
        "模型确认接口",
        "openai_compatible",
        &["gpt-image-1", "gpt-image-1.5"],
    );
    channel.model = "gpt-image-1.5".into();
    let channel_id = channel.id.clone();
    test.app.store.state.channels = vec![channel];
    test.app.channel = "模型确认接口".into();
    test.app.model = "gpt-image-1.5".into();
    CredentialStore::set(&channel_id, "sk-original-secret").unwrap();
    test.app.settings_section = "接口".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    test.click_label(settings_win, "编辑接口 模型确认接口");
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(form_win));
    assert_eq!(
        test.app.interface_models,
        vec!["gpt-image-1", "gpt-image-1.5"]
    );
    assert_eq!(test.app.interface_default_model, "gpt-image-1.5");
    assert_eq!(test.app.interface_key, "sk-original-secret");

    // 草稿修改在保存前不影响已保存接口；按 Esc 放弃修改。
    test.app.interface_name = "不应保存的改名".into();
    test.app.interface_url = "https://draft.example.test/v1".into();
    test.app.interface_models = vec!["gpt-image-1".into()];
    test.app.interface_key = "sk-draft-secret".into();
    test.frame();
    assert_eq!(test.app.store.state.channels[0].name, "模型确认接口");
    assert_eq!(test.app.store.state.channels[0].models.len(), 2);

    test.key_in(form_win, Key::Escape);
    assert!(!test.is_open(form_win));
    assert_eq!(test.app.store.state.channels[0].name, "模型确认接口");
    assert_eq!(
        test.app.store.state.channels[0].base_url,
        "https://example.test/v1"
    );
    assert_eq!(
        CredentialStore::get(&channel_id).as_deref(),
        Some("sk-original-secret")
    );

    // 重新打开弹窗重新加载已保存数据，保存后一次性更新名称、地址、模型、默认模型回退与密钥。
    test.click_label(settings_win, "编辑接口 模型确认接口");
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.interface_name, "模型确认接口");
    assert_eq!(test.app.interface_key, "sk-original-secret");

    test.app.interface_name = "模型改名接口".into();
    test.app.interface_url = "https://updated.example.test/v1".into();
    test.app.interface_models = vec!["gpt-image-1".into()];
    test.app.interface_default_model = "gpt-image-1.5".into(); // 已移除模型不作为默认模型，自动回退
    test.app.interface_key = "sk-updated-secret".into();
    test.click_label(form_win, "保存修改");
    for _ in 0..2 {
        test.frame();
    }

    assert!(!test.app.show_interface_form);
    assert!(!test.is_open(form_win));
    assert!(test.is_open(settings_win));
    let saved = &test.app.store.state.channels[0];
    assert_eq!(saved.name, "模型改名接口");
    assert_eq!(saved.base_url, "https://updated.example.test/v1");
    assert_eq!(saved.models, vec!["gpt-image-1"]);
    assert_eq!(saved.model, "gpt-image-1");
    assert_eq!(test.app.channel, "模型改名接口", "选中接口跟随改名同步");
    assert_eq!(test.app.model, "gpt-image-1");
    assert_eq!(
        CredentialStore::get(&channel_id).as_deref(),
        Some("sk-updated-secret")
    );
}

#[test]
fn interface_form_validates_duplicate_names_and_keeps_dialog_open() {
    let Some(mut test) = CanvasTest::new(1280.0, 860.0) else {
        return;
    };
    let channel_a = multi_model_channel("ch-a", "接口甲", "openai_compatible", &["gpt-image-1"]);
    let channel_b = multi_model_channel("ch-b", "接口乙", "openai_compatible", &["gpt-image-1"]);
    test.app.store.state.channels = vec![channel_a, channel_b];
    test.app.show_settings = true;

    // 编辑接口乙：改成接口甲的名称视为重名，但保留自身原名可通过校验。
    test.app.open_interface_form(Some("ch-b"));
    test.app.interface_name = "接口甲".into();
    assert!(!test.app.submit_interface_form());
    assert_eq!(
        test.app.interface_form_notice.as_deref(),
        Some("接口名称已经存在，请换一个名称")
    );
    assert!(test.app.show_interface_form);
    assert_eq!(test.app.store.state.channels[1].name, "接口乙");

    test.app.interface_name = "接口乙".into();
    test.app.interface_url.clear();
    assert!(!test.app.submit_interface_form());
    assert_eq!(
        test.app.interface_form_notice.as_deref(),
        Some("请填写接口名称和接口地址")
    );

    test.app.interface_url = "https://b.example.test/v1".into();
    test.app.interface_models.clear();
    test.app.interface_model.clear();
    assert!(!test.app.submit_interface_form());
    assert_eq!(
        test.app.interface_form_notice.as_deref(),
        Some("请至少添加或获取一个模型")
    );

    test.app.interface_models = vec!["gpt-image-2".into()];
    assert!(test.app.submit_interface_form());
    assert_eq!(test.app.store.state.channels[1].name, "接口乙");
    assert_eq!(test.app.store.state.channels[1].models, vec!["gpt-image-2"]);

    // 再次打开编辑弹窗时粒度回填已保存配置。
    test.app.open_interface_form(Some("ch-b"));
    assert_eq!(
        test.app.interface_granularities,
        vec!["1K", "2K", "4K", "8K"]
    );
    assert_eq!(
        default_interface_granularities("gemini_native"),
        vec!["1K", "2K", "4K"]
    );
}

#[test]
fn interface_form_sets_and_validates_max_concurrency() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let form_win = interface_form_window_id();
    test.app.store.state.channels.clear();
    test.app.show_settings = true;
    test.app.open_interface_form(None);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(form_win));
    assert_eq!(
        test.app.interface_max_concurrency, "3",
        "新增接口时最大并发默认 3"
    );
    assert!(
        !test.matching_points(form_win, "最大并发").is_empty(),
        "接口表单应展示「最大并发」设置项"
    );
    assert!(
        !test
            .matching_points(form_win, "接口最大并发输入")
            .is_empty(),
        "接口表单应提供最大并发输入框"
    );

    test.app.interface_name = "并发配置接口".into();
    test.app.interface_url = "https://example.test/v1".into();
    test.app.interface_key = "sk-conc-form".into();
    test.app.interface_models = vec!["gpt-image-1".into()];
    test.app.interface_max_concurrency = "4".into();
    assert!(test.app.submit_interface_form());
    let channel = test.app.store.state.channels[0].clone();
    assert_eq!(channel.max_concurrency(), 4);
    let persisted = crate::storage::store::Store::load(test.app.store.root.clone());
    assert_eq!(
        persisted.state.channels[0].max_concurrency, 4,
        "最大并发配置应持久化到 state.json"
    );
    // 父设置窗口的接口卡片摘要同步展示最大并发。
    for _ in 0..2 {
        test.frame();
    }
    let values: Vec<String> = test
        .win_ctx(settings_window_id())
        .accessibility()
        .nodes
        .iter()
        .filter_map(|(_, node)| node.value().map(str::to_string))
        .filter(|value| value.contains("并发") || value.contains("gpt-image"))
        .collect();
    assert!(
        values.iter().any(|v| v.contains("最大并发 4")),
        "接口列表卡片应展示「最大并发 4」摘要：{values:?}"
    );

    // 编辑接口时回填已保存的并发值；非法值（0 / 超出 10 / 非数字）被拒绝且不改动已保存配置。
    test.app.open_interface_form(Some(&channel.id));
    assert_eq!(test.app.interface_max_concurrency, "4");
    for invalid in ["0", "11", "abc"] {
        test.app.interface_max_concurrency = invalid.into();
        assert!(
            !test.app.submit_interface_form(),
            "最大并发 {invalid} 应被拒绝"
        );
        assert!(
            test.app
                .interface_form_notice
                .as_deref()
                .unwrap_or_default()
                .contains("最大并发"),
            "非法最大并发应给出提示"
        );
        assert_eq!(test.app.store.state.channels[0].max_concurrency, 4);
    }
    test.app.interface_max_concurrency = "2".into();
    assert!(test.app.submit_interface_form());
    assert_eq!(test.app.store.state.channels[0].max_concurrency(), 2);
}
