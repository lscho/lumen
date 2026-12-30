use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::app::config::default_interface_granularities;
use crate::app::delete::DeleteTarget;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::app::window_spec::settings_window_id;
use crate::storage::credentials::CredentialStore;
use cpui::Key;
use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[test]
fn settings_granularity_selection_controls_new_channel_and_live_cards() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings_win = settings_window_id();
    test.app.store.state.channels.clear();
    test.app.settings_section = "接口".into();
    test.app.settings_query.clear();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_granularities = default_interface_granularities("openai_compatible");
    test.app.show_settings = true;
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(settings_win));
    assert_eq!(test.app.interface_granularities, vec!["1K", "2K"]);

    let scroll_to_chip = |test: &mut CanvasTest, label: &str, nth: usize| {
        let mut found = None;
        for i in 0..24 {
            let points = test.matching_points(settings_win, label);
            if let Some((pt, _)) = points.get(nth) {
                if pt.1 > 110.0 && pt.1 < 650.0 {
                    found = Some(*pt);
                    break;
                }
                let dy = if pt.1 >= 650.0 { 180.0 } else { -180.0 };
                test.scroll_in(settings_win, (640.0, 420.0), dy);
            } else if i < 12 {
                test.scroll_in(settings_win, (640.0, 420.0), 180.0);
            } else {
                test.scroll_in(settings_win, (640.0, 420.0), -180.0);
            }
        }
        found.unwrap_or_else(|| panic!("设置窗口未找到可见的 {label} (nth={nth})"))
    };

    // 默认 OpenAI 勾选 1K/2K：点选 4K、再取消 1K 与 2K 中的 2K（留下 4K 单项后不可再取消最后一项）。
    let pt = scroll_to_chip(&mut test, "支持粒度 4K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["1K", "2K", "4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 2K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["1K", "4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 1K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 4K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(
        test.app.interface_granularities,
        vec!["4K"],
        "最后一项不可取消"
    );

    // 再勾选 2K → 最终勾选为 2K/4K，填入接口信息点击「添加接口」。
    let pt = scroll_to_chip(&mut test, "支持粒度 2K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["2K", "4K"]);

    test.app.interface_name = "仅2K4K接口".into();
    test.app.interface_model = "gemini-nano-banana-3".into();
    test.app.interface_key = "sk-test-granularity".into();
    test.app.interface_url = "https://example.test/v1".into();
    let add_pt = loop {
        let pts = test.matching_points(settings_win, "添加接口");
        if let Some((pt, clickable)) = pts.first()
            && *clickable
            && pt.1 > 100.0
            && pt.1 < 660.0
        {
            break *pt;
        }
        test.scroll_in(settings_win, (640.0, 420.0), 180.0);
    };
    test.click_in(settings_win, add_pt);
    assert_eq!(test.app.store.state.channels.len(), 1);
    assert_eq!(test.app.store.state.channels[0].name, "仅2K4K接口");
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K"]
    );
    assert_eq!(test.app.channel, "仅2K4K接口");
    assert_eq!(
        test.app.resolution, "2K",
        "新接口默认 1K 不在勾选内，自动回退为 2K"
    );

    // 工作台只显示 2K / 4K，不显示 1K / 8K。
    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "4K");
    assert!(studio_panel_point(&test, "2K").is_some());
    assert!(studio_panel_point(&test, "4K").is_some());
    assert!(test.matching_points(cpui::Window::MAIN, "1K").is_empty());
    assert!(test.matching_points(cpui::Window::MAIN, "8K").is_empty());

    // 在已有接口卡片上勾选 8K：卡片粒度行就在卡片「删除」按钮上方 120px 内，据此与新增表单中的同名按钮区分。
    let card_chip_pt = {
        let mut found = None;
        for _ in 0..30 {
            let chips = test.matching_points(settings_win, "支持粒度 8K");
            let deletes = test.matching_points(settings_win, "删除");
            'outer: for (dpt, dclick) in &deletes {
                if !*dclick || dpt.1 < 150.0 || dpt.1 > 650.0 {
                    continue;
                }
                for (cpt, cclick) in &chips {
                    if *cclick && cpt.1 < dpt.1 && dpt.1 - cpt.1 < 120.0 && cpt.1 > 105.0 {
                        found = Some(*cpt);
                        break 'outer;
                    }
                }
            }
            if found.is_some() {
                break;
            }
            test.scroll_in(settings_win, (640.0, 420.0), 180.0);
        }
        found.expect("接口卡片内的支持粒度 8K 按钮")
    };
    test.click_in(settings_win, card_chip_pt);
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K", "8K"]
    );

    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "8K");
    assert!(
        studio_panel_point(&test, "8K").is_some(),
        "卡片勾选 8K 后参数面板动态显示 8K"
    );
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

    let Some(mut test) = CanvasTest::new(1280.0, 860.0) else {
        return;
    };
    test.app.store.state.channels.clear();
    test.app.interface_name = "多模型接口".into();
    test.app.interface_url = "https://api.example.test/v1".into();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_models = vec!["gpt-image-1".into(), "gpt-image-1.5".into()];

    test.app.add_interface_from_form();
    assert!(test.app.store.state.channels.is_empty());
    assert!(
        test.app
            .settings_notice
            .as_deref()
            .unwrap_or("")
            .contains("API Key")
    );

    let secret = "sk-secret-upfront-only";
    test.app.interface_key = secret.into();
    test.app.add_interface_from_form();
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
    test.app.interface_name = "Gemini 多模型".into();
    test.app.interface_url = "https://generativelanguage.googleapis.com".into();
    test.app.interface_protocol = "gemini_native".into();
    test.app.interface_key = "sk-gemini-test".into();
    test.app.interface_model = "gemini-2.5-flash-image".into();
    test.app.add_interface_from_form();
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
    test.app.store.state.channels.clear();
    test.app.settings_section = "接口".into();
    test.app.settings_query.clear();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_url = format!("http://{address}/v1");
    test.app.interface_key = "sk-ui-fetch-secret".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    let fetch_point = scroll_settings_to_label(&mut test, "获取模型");
    assert!(
        !test
            .matching_points(settings_window_id(), "仅保留 gpt-image")
            .is_empty()
    );
    test.click_in(settings_window_id(), fetch_point);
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

    // 协议切换后清空旧协议的模型选项，Gemini 只能手动维护模型。
    let protocol_point = scroll_settings_to_label(&mut test, "新增接口协议选择");
    test.click_in(settings_window_id(), protocol_point);
    test.click_label(settings_window_id(), "Gemini 原生");
    test.frame();
    assert_eq!(test.app.interface_protocol, "gemini_native");
    assert!(test.app.interface_models.is_empty());
    let input_point = scroll_settings_to_label(&mut test, "新增接口模型输入");
    assert!(
        !test
            .matching_points(settings_window_id(), "获取模型")
            .iter()
            .any(|(point, clickable)| *clickable && point.1 > 110.0 && point.1 < 650.0),
        "Gemini 协议下不应显示获取模型按钮"
    );
    test.click_in(settings_window_id(), input_point);
    test.type_in(settings_window_id(), "gemini-2.5-flash-image");
    let add_point = scroll_settings_to_label(&mut test, "新增接口添加模型");
    test.click_in(settings_window_id(), add_point);
    assert_eq!(test.app.interface_models, vec!["gemini-2.5-flash-image"]);
    assert!(test.app.interface_model.is_empty());
}

#[test]
fn removing_saved_channel_model_requires_confirmation_and_keeps_one_model() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let mut channel = multi_model_channel(
        "remove-model-channel",
        "模型确认接口",
        "openai_compatible",
        &["gpt-image-1", "gpt-image-1.5"],
    );
    channel.model = "gpt-image-1.5".into();
    let channel_id = channel.id.clone();
    test.app.store.state.channels = vec![channel];
    test.app.channel = "模型确认接口".into();
    test.app.model = "gpt-image-1.5".into();
    test.app.settings_section = "接口".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    test.app.request_delete(DeleteTarget::ChannelModel {
        channel_id: channel_id.clone(),
        model: "gpt-image-1.5".into(),
    });
    assert_eq!(test.app.store.state.channels[0].models.len(), 2);
    assert_eq!(test.app.confirm_parent, settings_window_id());
    for _ in 0..3 {
        test.frame();
    }
    let confirm_win = confirm_dialog_window_id();
    assert!(test.is_open(confirm_win));
    assert_eq!(
        test.app.window_options(confirm_win).parent,
        Some(settings_window_id())
    );
    assert_eq!(test.app.store.state.channels[0].models.len(), 2);

    test.key_in(confirm_win, Key::Enter);
    assert!(!test.is_open(confirm_win));
    assert_eq!(test.app.store.state.channels[0].models, vec!["gpt-image-1"]);
    assert_eq!(test.app.store.state.channels[0].model, "gpt-image-1");
    assert_eq!(test.app.model, "gpt-image-1");

    // 最后一个模型受保护，即使直接调用删除逻辑也不会清空。
    test.app.delete_channel_model(&channel_id, "gpt-image-1");
    assert_eq!(test.app.store.state.channels[0].models, vec!["gpt-image-1"]);
}
