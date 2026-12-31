use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerSplitJob;
use crate::layer_split::LayerSplitOutcome;
use crate::layers;
use cpui::Bitmap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn topbar_smart_layering_opens_page_and_exports_psd_via_native_save_dialog() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-gemini-layer".into(),
        name: "Gemini 官方".into(),
        kind: "Gemini".into(),
        base_url: "https://generativelanguage.googleapis.com".into(),
        model: "gemini-nano-banana-3".into(),
        models: vec!["gemini-nano-banana-3".into()],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into()],
        max_concurrency: 3,
    }];
    test.app.page = Page::Studio;
    test.frame();

    test.click_label(main, "智能分层");
    test.frame();
    assert!(test.app.page == Page::LayerSplit);
    assert_eq!(test.app.layer_split.model, "gemini-nano-banana-3");
    assert!(!test.matching_points(main, "接口渠道").is_empty());
    assert!(!test.matching_points(main, "模型 ID").is_empty());

    // 未选原图时「开始智能分层」处于禁用态，点击不会启动任务。
    assert!(test.app.layer_split.source_bitmap.is_none());
    test.click_label(main, "开始智能分层");
    assert!(!test.app.layer_split.busy);
    assert!(test.app.layer_split.source_bytes.is_empty());
    assert_eq!(test.app.layer_split.error, None);

    let rgba = [80_u8, 120, 200, 255].repeat(16 * 12);
    let png = layers::encode_png(16, 12, &rgba).unwrap();
    test.app
        .set_layer_split_source_bytes(
            png,
            "海报原图.png".into(),
            Some(PathBuf::from("/tmp/海报原图.png")),
        )
        .unwrap();
    assert_eq!(test.app.layer_split.source_size, (16, 12));
    assert_eq!(
        test.app.layer_split.preview_mode,
        LayerPreviewMode::Original
    );

    let session_id = test.app.layer_split.session_id;
    let make_layer = |name: &str, is_bg: bool, px: [u8; 4]| {
        layers::SplitLayer::new(
            name.into(),
            true,
            is_bg,
            16,
            12,
            px.to_vec().repeat(16 * 12),
            0,
        )
    };
    test.app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![
            make_layer("背景（已补全）", true, [20, 30, 40, 255]),
            make_layer("人物", false, [200, 60, 60, 180]),
            make_layer("文字", false, [250, 250, 250, 255]),
        ]),
    });
    assert_eq!(test.app.layer_split.layers.len(), 3);
    assert_eq!(
        test.app.layer_split.preview_mode,
        LayerPreviewMode::Composite
    );

    // 页头「导出分层 PSD」触发系统原生 SaveFile 对话框，回传路径后后台编码落盘。
    test.frame();
    test.click_label(main, "导出分层 PSD");
    test.frame();
    let (dialog_id, kind) = test
        .dialog_requests
        .iter()
        .rev()
        .find(|(window, _, _)| *window == main)
        .map(|(_, id, kind)| (*id, *kind))
        .expect("点击导出后应请求原生文件对话框");
    assert_eq!(kind, cpui::FileDialogKind::SaveFile);

    let out_path = test.app.store.root.join("智能分层结果.psd");
    test.win_ctx_mut(main).input.file_dialog = Some((dialog_id, vec![out_path.clone()]));
    test.frame();
    for _ in 0..100 {
        test.frame();
        if !test.app.layer_split.export_busy {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.app.layer_split.export_busy, "导出任务应在后台完成");
    assert_eq!(test.app.layer_split.error, None);
    let written = fs::read(&out_path).expect("后台应已写出 PSD 文件");
    assert!(written.starts_with(b"8BPS"), "写出的文件必须是合法 PSD 头");
    assert!(test.app.layer_split.status.contains("已导出分层 PSD"));

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn smart_layering_subdivide_undo_and_canvas_placement_keep_alignment_and_order() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let app = &mut test.app;
    app.page = Page::LayerSplit;
    let (w, h) = (20_u32, 16_u32);
    let png = layers::encode_png(w, h, &[10, 20, 30, 255].repeat((w * h) as usize)).unwrap();
    app.set_layer_split_source_bytes(png, "场景.png".into(), Some(PathBuf::from("场景.png")))
        .unwrap();

    let mk = |name: &str, is_bg: bool, depth: usize, px: [u8; 4]| {
        layers::SplitLayer::new(
            name.into(),
            true,
            is_bg,
            w,
            h,
            px.to_vec().repeat((w * h) as usize),
            depth,
        )
    };
    let session_id = app.layer_split.session_id;
    app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![
            mk("背景", true, 0, [30, 30, 40, 255]),
            mk("人物", false, 0, [220, 60, 60, 230]),
            mk("吉他", false, 0, [200, 160, 40, 255]),
        ]),
    });
    assert_eq!(app.layer_split.layers.len(), 3);
    let person_id = app.layer_split.layers[1].id.clone();

    // 单层二次细拆原位替换父层：栈变为 [背景, 人物上, 人物下, 吉他]。
    app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::SubLayer {
            session_id,
            parent_id: person_id.clone(),
        },
        result: Ok(vec![
            mk("人物上", false, 1, [220, 80, 80, 230]),
            mk("人物下", false, 1, [180, 40, 40, 230]),
        ]),
    });
    let names: Vec<&str> = app
        .layer_split
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    assert_eq!(names, vec!["背景", "人物上", "人物下", "吉他"]);
    assert_eq!(app.layer_split.backups.len(), 1);
    assert_eq!(app.layer_split.layers[1].depth, 1);
    assert!(app.layer_split.selected_layer_id.as_deref() != Some(person_id.as_str()));

    // 撤销细拆把父层放回索引 1。
    app.undo_layer_subdivide();
    assert_eq!(app.layer_split.layers.len(), 3);
    assert_eq!(app.layer_split.layers[1].name, "人物");
    assert_eq!(
        app.layer_split.selected_layer_id.as_deref(),
        Some(app.layer_split.layers[1].id.as_str())
    );
    assert!(app.layer_split.backups.is_empty());

    // 再次细拆，改名并隐藏顶层「吉他」。
    app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::SubLayer {
            session_id,
            parent_id: person_id,
        },
        result: Ok(vec![
            mk("人物上", false, 1, [220, 80, 80, 230]),
            mk("人物下", false, 1, [180, 40, 40, 230]),
        ]),
    });
    app.layer_split.layers[1].name = "人物头部（中文）".into();
    app.layer_split.layers[3].visible = false;
    app.refresh_layer_split_preview();

    let psd_bytes = layers::encode_split_layers_psd(&app.layer_split.layers).unwrap();
    assert!(psd_bytes.starts_with(b"8BPS"));
    assert!(psd_bytes.len() > 100);

    // 可见图层按底→顶顺序写入项目资源并同坐标叠放到画布（隐藏层不放入）。
    let assets_dir = app.current_assets_dir();
    fs::create_dir_all(&assets_dir).unwrap();
    let mut items = Vec::new();
    for (i, layer) in app
        .layer_split
        .layers
        .iter()
        .filter(|l| l.visible)
        .enumerate()
    {
        let path = assets_dir.join(format!("test-visible-{i}.png"));
        fs::write(
            &path,
            layers::encode_png(layer.width, layer.height, &layer.rgba).unwrap(),
        )
        .unwrap();
        items.push((
            path,
            layer.name.clone(),
            layer.width,
            layer.height,
            layer.rgba.clone(),
        ));
    }
    assert_eq!(items.len(), 3);

    let nodes_before = app.canvas_scene.nodes.len();
    assert_eq!(app.insert_layer_assets_into_canvas(items), 3);
    assert!(app.page == Page::Canvas);
    let new_nodes = &app.canvas_scene.nodes[nodes_before..];
    assert_eq!(new_nodes.len(), 3);
    for window in new_nodes.windows(2) {
        assert_eq!((window[0].x, window[0].y), (window[1].x, window[1].y));
        assert_eq!(
            (window[0].width, window[0].height),
            (window[1].width, window[1].height)
        );
    }
    assert!(new_nodes[0].title.starts_with("背景"));
    assert!(new_nodes[1].title.starts_with("人物头部（中文）"));
    assert!(new_nodes[2].title.starts_with("人物下"));
    for node in new_nodes {
        assert!(app.local_assets[node.asset_index].is_file());
    }
    assert_eq!(app.canvas_scene.selected_ids.len(), 1);

    // 放入画布支持撤销（⌘Z）。
    app.undo_canvas();
    assert_eq!(app.canvas_scene.nodes.len(), nodes_before);

    // 拆层进行中禁止换图，防止会话串数据。
    app.layer_split.busy = true;
    assert!(
        app.set_layer_split_source_bytes(png_dummy(), "新图.png".into(), None)
            .is_err()
    );
    app.layer_split.busy = false;

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn layer_split_model_select_and_resolution_sync_with_channel_config() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let ch_a = Channel {
        id: "ls-ch-a".into(),
        name: "接口甲".into(),
        kind: "Gemini 原生".into(),
        base_url: "https://example.test/gemini".into(),
        model: "gemini-2.5-flash-image".into(),
        models: vec![
            "gemini-2.5-flash-image".into(),
            "gemini-nano-banana-3".into(),
        ],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into(), "4K".into()],
        max_concurrency: 3,
    };
    let ch_b = Channel {
        id: "ls-ch-b".into(),
        name: "接口乙".into(),
        kind: "OpenAI 兼容".into(),
        base_url: "https://example.test/v1".into(),
        model: "nano-banana-3-turbo".into(),
        models: vec!["nano-banana-3-turbo".into(), "gpt-image-1".into()],
        enabled: true,
        protocol: "openai_compatible".into(),
        granularities: vec!["1K".into(), "4K".into()],
        max_concurrency: 3,
    };
    // 无 banana 模型时的默认兜底应回退到接口自身的默认模型，而非硬编码 ID。
    let plain_channel = Channel {
        models: vec!["gpt-image-1".into(), "gpt-image-1.5".into()],
        model: "gpt-image-1.5".into(),
        ..ch_b.clone()
    };
    assert_eq!(
        crate::layer_split::preferred_banana_model(&plain_channel),
        "gpt-image-1.5"
    );

    test.app.store.state.channels = vec![ch_a, ch_b];
    test.app.layer_split.channel_id.clear();
    test.app.layer_split.model.clear();
    test.app.page = Page::LayerSplit;
    for _ in 0..3 {
        test.frame();
    }

    // 默认选中含 banana 的接口甲，模型取自其列表中的 banana 模型，分辨率取接口支持粒度。
    assert_eq!(test.app.layer_split.channel_id, "ls-ch-a");
    assert_eq!(test.app.layer_split.model, "gemini-nano-banana-3");
    assert_eq!(test.app.layer_split.image_size, "2K");
    assert!(!test.matching_points(main, "选择拆层模型").is_empty());
    // 模型协议提示位于右侧主操作按钮正上方，不再内嵌在参数卡片里；底部不再有固定说明行。
    let hint_pt = test
        .matching_points(main, "Gemini 原生协议 · 支持多图层透明通道返回")
        .first()
        .map(|(pt, _)| *pt)
        .expect("Gemini 原生协议提示");
    let start_pt = test
        .matching_points(main, "开始智能分层")
        .first()
        .map(|(pt, _)| *pt)
        .expect("开始智能分层按钮");
    assert!(
        hint_pt.1 < start_pt.1 && (hint_pt.1 - start_pt.1).abs() < 60.0,
        "模型提示应紧贴在主按钮上方：hint={hint_pt:?} button={start_pt:?}"
    );
    assert!(
        !test
            .win_ctx(main)
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| {
                let label = node.label().unwrap_or("");
                let value = node.value().unwrap_or("");
                label.contains("模型按图层张数") || value.contains("模型按图层张数")
            }),
        "左下角不应再显示固定说明行"
    );
    assert!(!test.matching_points(main, "1K").is_empty());
    assert!(!test.matching_points(main, "2K").is_empty());
    assert!(!test.matching_points(main, "4K").is_empty());
    assert!(test.matching_points(main, "8K").is_empty());

    // 模型只能从当前接口模型列表下拉选择；选中列表内其他模型后不会被偏好逻辑覆盖。
    test.click_label(main, "选择拆层模型");
    test.click_label(main, "gemini-2.5-flash-image");
    test.frame();
    assert_eq!(test.app.layer_split.model, "gemini-2.5-flash-image");

    // 切换到接口乙：模型换成接口乙列表中的模型，分辨率同步接口乙粒度（不再出现写死的 2K）。
    test.click_label(main, "拆层接口渠道选择");
    test.click_label(main, "接口乙（OpenAI 兼容）");
    test.frame();
    assert_eq!(test.app.layer_split.channel_id, "ls-ch-b");
    assert_eq!(test.app.layer_split.model, "nano-banana-3-turbo");
    // OpenAI 兼容协议提示同样显示在主按钮上方。
    let warn_hint_pt = test
        .matching_points(
            main,
            "OpenAI 兼容入口不支持多层拆层，请改用 Gemini 原生协议",
        )
        .first()
        .map(|(pt, _)| *pt)
        .expect("OpenAI 兼容提示");
    let start_pt = test
        .matching_points(main, "开始智能分层")
        .first()
        .map(|(pt, _)| *pt)
        .expect("开始智能分层按钮");
    assert!(
        warn_hint_pt.1 < start_pt.1,
        "协议提示应位于主按钮上方：hint={warn_hint_pt:?} button={start_pt:?}"
    );
    assert_eq!(test.app.layer_split.image_size, "1K");
    assert!(!test.matching_points(main, "1K").is_empty());
    assert!(test.matching_points(main, "2K").is_empty());
    assert!(!test.matching_points(main, "4K").is_empty());
    assert!(test.matching_points(main, "8K").is_empty());

    // 打开模型下拉验证候选只来自当前接口列表。
    test.click_label(main, "选择拆层模型");
    test.frame();
    assert!(!test.matching_points(main, "nano-banana-3-turbo").is_empty());
    assert!(!test.matching_points(main, "gpt-image-1").is_empty());
    assert!(
        test.matching_points(main, "gemini-nano-banana-3")
            .is_empty()
    );
    test.key_in(main, cpui::Key::Escape);

    test.click_label(main, "4K");
    test.frame();
    assert_eq!(test.app.layer_split.image_size, "4K");

    // 在设置中修改当前接口的模型列表与支持粒度后，回到本页下一帧即自动收敛到新配置。
    if let Some(ch) = test
        .app
        .store
        .state
        .channels
        .iter_mut()
        .find(|channel| channel.id == "ls-ch-b")
    {
        ch.models = vec!["gpt-image-1".into()];
        ch.model = "gpt-image-1".into();
        ch.granularities = vec!["2K".into()];
    }
    test.frame();
    assert_eq!(test.app.layer_split.model, "gpt-image-1");
    assert_eq!(test.app.layer_split.image_size, "2K");
    assert!(test.matching_points(main, "1K").is_empty());
    assert!(!test.matching_points(main, "2K").is_empty());
    assert!(test.matching_points(main, "4K").is_empty());
}

#[test]
fn studio_text_and_image_results_can_enter_layer_split() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-gemini-studio-layer".into(),
        name: "Gemini 官方".into(),
        kind: "Gemini".into(),
        base_url: "https://generativelanguage.googleapis.com".into(),
        model: "gemini-nano-banana-3".into(),
        models: vec!["gemini-nano-banana-3".into()],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into()],
        max_concurrency: 3,
    }];
    let rgba = [96_u8, 150, 210, 255].repeat(16 * 12);
    let png = layers::encode_png(16, 12, &rgba).unwrap();
    let result_path = test.app.store.root.join("studio-result.png");
    fs::write(&result_path, &png).unwrap();
    test.app.studio_paths = vec![result_path.clone()];
    test.app.studio_bitmaps = vec![Bitmap::from_png(&png).expect("bitmap")];
    test.app.selected = 0;

    for generation_mode in [0, 1] {
        test.app.page = Page::Studio;
        test.app.generation_mode = generation_mode;
        test.app.more_settings_open = false;
        for _ in 0..3 {
            test.frame();
        }
        test.click_label(main, "加入智能分层");
        test.frame();
        assert!(
            test.app.page == Page::LayerSplit,
            "文生图/图生图结果应能进入智能分层页（mode={generation_mode}）"
        );
        assert_eq!(test.app.layer_split.source_name, "studio-result.png");
        assert_eq!(test.app.layer_split.source_size, (16, 12));
        assert_eq!(test.app.layer_split.source_bytes, png);
        assert!(test.app.layer_split.error.is_none());
    }
}

#[test]
fn layer_split_page_can_pick_current_studio_result() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-gemini-studio-pick".into(),
        name: "Gemini 官方".into(),
        kind: "Gemini".into(),
        base_url: "https://generativelanguage.googleapis.com".into(),
        model: "gemini-nano-banana-3".into(),
        models: vec!["gemini-nano-banana-3".into()],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into()],
        max_concurrency: 3,
    }];
    let png_a = layers::encode_png(16, 12, &[20_u8, 40, 60, 255].repeat(16 * 12)).unwrap();
    let png_b = layers::encode_png(16, 12, &[200_u8, 90, 30, 255].repeat(16 * 12)).unwrap();
    let path_a = test.app.store.root.join("studio-a.png");
    let path_b = test.app.store.root.join("studio-b.png");
    fs::write(&path_a, &png_a).unwrap();
    fs::write(&path_b, &png_b).unwrap();
    test.app.studio_paths = vec![path_a, path_b];
    test.app.studio_bitmaps = vec![
        Bitmap::from_png(&png_a).expect("bitmap a"),
        Bitmap::from_png(&png_b).expect("bitmap b"),
    ];
    test.app.selected = 1;
    test.app.page = Page::LayerSplit;
    for _ in 0..3 {
        test.frame();
    }

    test.click_label(main, "工作台结果");
    test.frame();
    assert_eq!(test.app.layer_split.source_name, "studio-b.png");
    assert_eq!(test.app.layer_split.source_size, (16, 12));
    assert_eq!(test.app.layer_split.source_bytes, png_b);
    assert!(test.app.layer_split.error.is_none());
}

#[test]
fn layer_split_page_uploads_splits_two_panes_with_resizable_splitter_and_zoom() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-ls-view".into(),
        name: "Gemini 官方".into(),
        kind: "Gemini".into(),
        base_url: "https://generativelanguage.googleapis.com".into(),
        model: "gemini-nano-banana-3".into(),
        models: vec!["gemini-nano-banana-3".into()],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into()],
        max_concurrency: 3,
    }];
    test.app.page = Page::LayerSplit;
    test.app.show_settings = false;
    for _ in 0..3 {
        test.frame();
    }

    // 无图状态：整块区域提示上传，可点击上传或拖入；不再有顶部预览切换 tabs。
    assert!(
        !test
            .matching_points(main, "上传一张图片开始智能分层")
            .is_empty()
    );
    assert!(
        !test
            .matching_points(main, "拖入图片到这里，或点击此处选择本地图片")
            .is_empty()
    );
    assert!(test.matching_points(main, "合成预览").is_empty());
    assert!(test.matching_points(main, "单层预览").is_empty());

    // 点击「上传图片」按钮触发系统原生打开文件对话框。
    test.dialog_requests.clear();
    test.click_label(main, "上传图片");
    for _ in 0..2 {
        test.frame();
    }
    assert!(
        test.dialog_requests.iter().any(|(window, _, kind)| {
            *window == main && *kind == cpui::FileDialogKind::OpenFile
        }),
        "点击上传应请求原生文件选择框：{:?}",
        test.dialog_requests
    );

    // 点击上传区域任意位置（文字处）同样触发上传。
    test.dialog_requests.clear();
    test.click_label(main, "上传一张图片开始智能分层");
    for _ in 0..2 {
        test.frame();
    }
    assert!(
        test.dialog_requests.iter().any(|(window, _, kind)| {
            *window == main && *kind == cpui::FileDialogKind::OpenFile
        }),
        "点击上传引导区任意位置都应打开文件选择框"
    );

    // 载入原图但尚未分层：单栏显示原图，可滚轮缩放。
    let (w, h) = (160_u32, 120_u32);
    let png = layers::encode_png(w, h, &[90, 140, 210, 255].repeat((w * h) as usize)).unwrap();
    test.app
        .set_layer_split_source_bytes(
            png,
            "海报原图.png".into(),
            Some(PathBuf::from("海报原图.png")),
        )
        .unwrap();
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.matching_points(main, "分层结果").is_empty());
    let source_pt = test
        .matching_points(main, "原图预览")
        .first()
        .map(|(pt, _)| *pt)
        .expect("单栏原图预览区域");
    test.scroll_in(main, source_pt, -240.0);
    for _ in 0..2 {
        test.frame();
    }
    assert!(
        test.app.layer_split.source_view.zoom > 1.0,
        "原图栏应支持滚轮放大：zoom={}",
        test.app.layer_split.source_view.zoom
    );
    assert_eq!(test.app.layer_split.result_view.zoom, 1.0);
    let handle_before = test.matching_points(main, "拖动调整分栏宽度");
    assert!(handle_before.is_empty(), "未分层前不显示分栏分割线");

    // 分层成功：左侧原图、右侧分层结果两栏布局。
    let session_id = test.app.layer_split.session_id;
    let mk = |name: &str, is_bg: bool, px: [u8; 4]| {
        layers::SplitLayer::new(
            name.into(),
            true,
            is_bg,
            w,
            h,
            px.to_vec().repeat((w * h) as usize),
            0,
        )
    };
    test.app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![
            mk("背景", true, [30, 40, 60, 255]),
            mk("人物", false, [200, 80, 60, 200]),
            mk("文字", false, [250, 250, 250, 255]),
        ]),
    });
    for _ in 0..3 {
        test.frame();
    }
    assert_eq!(
        test.app.layer_split.result_view.zoom, 1.0,
        "分层成功应重置结果视图"
    );
    let source_pt = test
        .matching_points(main, "原图预览")
        .first()
        .map(|(pt, _)| *pt)
        .expect("左侧原图栏");
    let result_pt = test
        .matching_points(main, "分层结果预览")
        .first()
        .map(|(pt, _)| *pt)
        .expect("右侧分层结果栏");
    assert!(result_pt.0 > source_pt.0, "分层结果应位于原图右侧");
    assert!(
        !test.matching_points(main, "分层结果").is_empty(),
        "右侧栏标题应为分层结果"
    );
    assert!(
        !test.matching_points(main, "拖动调整分栏宽度").is_empty(),
        "两栏之间应有可拖动分割线"
    );

    // 两侧独立支持滚轮缩放。
    let source_zoom_before = test.app.layer_split.source_view.zoom;
    let result_zoom_before = test.app.layer_split.result_view.zoom;
    test.scroll_in(main, result_pt, -240.0);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.layer_split.result_view.zoom > result_zoom_before);
    assert_eq!(
        test.app.layer_split.source_view.zoom, source_zoom_before,
        "缩放结果栏不应改变原图栏"
    );
    test.scroll_in(main, source_pt, -240.0);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.layer_split.source_view.zoom > source_zoom_before);
    // 滚轮向下缩小。
    let zoom_before_out = test.app.layer_split.source_view.zoom;
    test.scroll_in(main, source_pt, 240.0);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.layer_split.source_view.zoom < zoom_before_out);

    // 原图栏按住拖拽平移视图：平移量随指针位移变化，缩放保持不变。
    let pan_before = (
        test.app.layer_split.source_view.pan_x,
        test.app.layer_split.source_view.pan_y,
    );
    let source_zoom_snapshot = test.app.layer_split.source_view.zoom;
    test.drag_in(main, source_pt, (source_pt.0 + 40.0, source_pt.1 + 20.0));
    for _ in 0..2 {
        test.frame();
    }
    assert!(
        (test.app.layer_split.source_view.pan_x - pan_before.0 - 40.0).abs() < 1.0,
        "原图栏拖拽应平移视图：before={pan_before:?} after=({}, {})",
        test.app.layer_split.source_view.pan_x,
        test.app.layer_split.source_view.pan_y
    );
    assert!(
        (test.app.layer_split.source_view.zoom - source_zoom_snapshot).abs() < 1e-6,
        "平移不应改变缩放"
    );

    // 拖动「重置视图」恢复各自 100%。
    let reset_points: Vec<(f32, f32)> = test
        .matching_points(main, "重置视图")
        .into_iter()
        .map(|(pt, _)| pt)
        .collect();
    assert_eq!(reset_points.len(), 2, "左右两栏各自应有重置视图按钮");
    test.click_in(main, reset_points[0]);
    for _ in 0..2 {
        test.frame();
    }
    assert!((test.app.layer_split.source_view.zoom - 1.0).abs() < 1e-6);
    assert!(
        test.app.layer_split.result_view.zoom > 1.0,
        "只重置被点击的一侧"
    );

    // 拖动中间分割线调整左右分栏比例，并受最小宽度约束。
    let splitter = test
        .matching_points(main, "拖动调整分栏宽度")
        .first()
        .map(|(pt, _)| *pt)
        .expect("分割线可点击区域");
    let ratio_before = test.app.layer_split.split_ratio;
    test.drag_in(main, splitter, (splitter.0 + 140.0, splitter.1));
    for _ in 0..2 {
        test.frame();
    }
    let ratio_after = test.app.layer_split.split_ratio;
    assert!(
        ratio_after > ratio_before + 0.05,
        "向右拖动分割线应增大左侧占比：before={ratio_before} after={ratio_after}"
    );
    // 左侧栏变宽后，右侧结果栏的中心应明显右移。
    let result_pt_after = test
        .matching_points(main, "分层结果预览")
        .first()
        .map(|(pt, _)| *pt)
        .expect("拖动后右侧结果栏");
    assert!(
        result_pt_after.0 > result_pt.0 + 50.0,
        "左侧变宽后右侧栏应右移：before={} after={}",
        result_pt.0,
        result_pt_after.0
    );
    // 拖到最左：受最小分栏宽度限制不会归零。
    let splitter = test
        .matching_points(main, "拖动调整分栏宽度")
        .first()
        .map(|(pt, _)| *pt)
        .expect("分割线");
    test.drag_in(main, splitter, (2.0, splitter.1));
    for _ in 0..2 {
        test.frame();
    }
    let ratio_min = test.app.layer_split.split_ratio;
    assert!(
        ratio_min >= 0.15 && ratio_min < ratio_before,
        "拖到最左应被夹紧在合法范围：{ratio_min}"
    );
    assert!(!test.app.layer_split.splitter_dragging, "松手后应结束拖动");

    // 单层预览：右侧栏显示单层并出现「查看合成」返回按钮，返回后恢复合成预览。
    test.click_label_nth(main, "单层", 0);
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.layer_split.preview_mode, LayerPreviewMode::Single);
    assert!(!test.matching_points(main, "查看合成").is_empty());
    test.click_label(main, "查看合成");
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(
        test.app.layer_split.preview_mode,
        LayerPreviewMode::Composite
    );
    assert!(test.matching_points(main, "查看合成").is_empty());

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn layer_split_ratio_and_pane_zoom_helpers_keep_anchor_and_bounds() {
    use crate::layer_split::LAYER_PANE_MAX_ZOOM;
    use crate::layer_split::LAYER_PANE_MIN_ZOOM;
    use crate::layer_split::LAYER_SPLIT_HANDLE_W;
    use crate::layer_split::LayerPaneView;
    use crate::layer_split::layer_split_clamp_ratio;
    use crate::layer_split::layer_split_ratio_for_pointer;

    let low = layer_split_clamp_ratio(0.0, 1000.0, 12.0);
    let high = layer_split_clamp_ratio(1.0, 1000.0, 12.0);
    assert!((low - 180.0 / 988.0).abs() < 1e-5);
    assert!((low + high - 1.0).abs() < 1e-5);
    assert_eq!(layer_split_clamp_ratio(f32::NAN, 1000.0, 12.0), 0.5);
    // 指针位于分割线中点时比例保持不变。
    let ratio = layer_split_ratio_for_pointer(500.0, 0.0, 1000.0, LAYER_SPLIT_HANDLE_W);
    assert!((ratio - (500.0 - 6.0) / 988.0).abs() < 1e-5);
    // 窄窗口下两侧仍保证最小宽度。
    let narrow = layer_split_ratio_for_pointer(0.0, 0.0, 420.0, 12.0);
    assert!((narrow - 180.0 / 408.0).abs() < 1e-5);

    // 缩放以指针为锚点：锚点处的画面坐标在缩放前后保持不动。
    let mut view = LayerPaneView::default();
    let center = (400.0, 300.0);
    let anchor = (520.0, 260.0);
    let world_before = (
        (anchor.0 - center.0 - view.pan_x) / view.zoom,
        (anchor.1 - center.1 - view.pan_y) / view.zoom,
    );
    view.zoom_about(anchor, center, 2.0);
    assert!((view.zoom - 2.0).abs() < 1e-6);
    let world_after = (
        (anchor.0 - center.0 - view.pan_x) / view.zoom,
        (anchor.1 - center.1 - view.pan_y) / view.zoom,
    );
    assert!((world_before.0 - world_after.0).abs() < 1e-4);
    assert!((world_before.1 - world_after.1).abs() < 1e-4);
    // 缩放上下限。
    view.zoom_about(center, center, 1e9);
    assert!((view.zoom - LAYER_PANE_MAX_ZOOM).abs() < 1e-6);
    view.zoom_about(center, center, 1e-12);
    assert!((view.zoom - LAYER_PANE_MIN_ZOOM).abs() < 1e-6);
    // 重置回到 100% 居中。
    view.reset();
    assert_eq!(view.zoom, 1.0);
    assert_eq!((view.pan_x, view.pan_y), (0.0, 0.0));
    assert!(!view.dragging);
}

#[test]
fn layer_shift_hit_test_and_drag_commit_update_layer_pixels() {
    use crate::layer_split::LayerPreviewMode;
    use crate::layer_split::LayerSplitJob;
    use crate::layer_split::LayerSplitOutcome;
    use crate::layers::shift_layer_rgba;

    // 纯函数：整画布平移裁掉越界部分，移出位置填透明，零位移保持原样。
    let (w, h) = (4_u32, 3_u32);
    let mut rgba = vec![0_u8; (w * h * 4) as usize];
    let put = |buf: &mut [u8], x: usize, y: usize, px: [u8; 4]| {
        let off = (y * w as usize + x) * 4;
        buf[off..off + 4].copy_from_slice(&px);
    };
    put(&mut rgba, 1, 1, [200, 10, 20, 255]);
    let moved = shift_layer_rgba(&rgba, w, h, 1, 1);
    let alpha_at = |buf: &[u8], x: usize, y: usize| buf[(y * w as usize + x) * 4 + 3];
    assert_eq!(alpha_at(&moved, 2, 2), 255);
    assert_eq!(alpha_at(&moved, 1, 1), 0);
    assert_eq!(
        moved.iter().filter(|&&v| v != 0).count(),
        4,
        "只应保留 1 个完整像素"
    );
    let clipped = shift_layer_rgba(&rgba, w, h, -5, 0);
    assert!(clipped.iter().all(|&v| v == 0), "移出画布应全部被裁掉");
    assert_eq!(shift_layer_rgba(&rgba, w, h, 0, 0), rgba);

    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let app = &mut test.app;
    app.page = Page::LayerSplit;
    let (mw, mh) = (24_u32, 16_u32);
    let png = layers::encode_png(mw, mh, &[10, 20, 30, 255].repeat((mw * mh) as usize)).unwrap();
    app.set_layer_split_source_bytes(png, "场景.png".into(), Some(PathBuf::from("场景.png")))
        .unwrap();
    // 背景层全不透明；前景层只在 (8..16, 4..12) 区域有 8×8 不透明块。
    let mut fg_rgba = vec![0_u8; (mw * mh * 4) as usize];
    for y in 4..12 {
        for x in 8..16 {
            let off = ((y * mw + x) * 4) as usize;
            fg_rgba[off..off + 4].copy_from_slice(&[220, 50, 50, 255]);
        }
    }
    let bg = layers::SplitLayer::new(
        "背景".into(),
        true,
        true,
        mw,
        mh,
        [30, 40, 60, 255].repeat((mw * mh) as usize),
        0,
    );
    let fg = layers::SplitLayer::new("扇子".into(), true, false, mw, mh, fg_rgba, 0);
    let fg_id = fg.id.clone();
    let bg_id = bg.id.clone();
    let session_id = app.layer_split.session_id;
    app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![bg, fg]),
    });
    assert_eq!(app.layer_split.preview_mode, LayerPreviewMode::Composite);

    // 命中测试：重叠处选中最上层可见图层，空白处穿透到背景，画布外返回 None。
    assert_eq!(
        app.layer_split_hit_layer_id((12.0, 8.0)).as_deref(),
        Some(fg_id.as_str())
    );
    assert_eq!(
        app.layer_split_hit_layer_id((1.0, 1.0)).as_deref(),
        Some(bg_id.as_str())
    );
    assert_eq!(app.layer_split_hit_layer_id((30.0, 8.0)), None);

    // 开始拖动：选中命中图层并生成底图 + 拖动层位图；按显示缩放换算像素偏移。
    assert!(app.begin_layer_split_drag((100.0, 200.0), (12.0, 8.0)));
    assert_eq!(
        app.layer_split.selected_layer_id.as_deref(),
        Some(fg_id.as_str())
    );
    let drag = app.layer_split.layer_drag.as_ref().expect("拖动会话");
    assert_eq!(drag.offset, (0, 0));
    assert!(
        drag.base_bitmap.is_some(),
        "合成模式应预合成不含被拖层的底图"
    );
    // 每画布像素对应 10 屏幕像素：右移 30 / 下移 20 → 偏移 (3, 2)。
    app.update_layer_split_drag((130.0, 220.0), 10.0, 10.0);
    assert_eq!(app.layer_split.layer_drag.as_ref().unwrap().offset, (3, 2));
    app.finish_layer_split_drag();
    assert!(app.layer_split.layer_drag.is_none());

    let fg_index = app
        .layer_split
        .layers
        .iter()
        .position(|layer| layer.id == fg_id)
        .unwrap();
    let fg_layer = &app.layer_split.layers[fg_index];
    assert!(fg_layer.png_path.is_none(), "移动后旧缓存 PNG 应失效");
    let alpha_at = |x: u32, y: u32| fg_layer.rgba[((y * mw + x) * 4 + 3) as usize];
    assert_eq!(alpha_at(11, 6), 255, "前景块应整体右移 3、下移 2");
    assert_eq!(alpha_at(8, 4), 0, "原位置应清空为透明");
    assert_eq!(alpha_at(18, 13), 255);
    assert_eq!(alpha_at(19, 14), 0, "越出 8×8 块的位置保持透明");
    let opaque_count = fg_layer.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
    assert_eq!(opaque_count, 64, "平移不应缩放或丢失块内像素");
    // 背景层保持不动。
    let bg_layer = &app.layer_split.layers[0];
    assert!(
        bg_layer
            .rgba
            .chunks_exact(4)
            .all(|px| px == [30, 40, 60, 255])
    );
    assert!(app.layer_split.preview_bitmap.is_some());
    assert!(
        app.layer_split.status.contains("已移动图层「扇子」"),
        "状态栏应提示移动结果：{}",
        app.layer_split.status
    );

    // 单层预览：只命中当前选中层，透明区域不命中。
    app.layer_split.preview_mode = LayerPreviewMode::Single;
    app.layer_split.selected_layer_id = Some(fg_id.clone());
    app.refresh_layer_split_preview();
    assert_eq!(
        app.layer_split_hit_layer_id((12.0, 8.0)).as_deref(),
        Some(fg_id.as_str())
    );
    assert_eq!(
        app.layer_split_hit_layer_id((1.0, 1.0)),
        None,
        "单层预览不应命中其他图层或透明区域"
    );
    assert!(app.begin_layer_split_drag((50.0, 50.0), (12.0, 8.0)));
    let drag = app.layer_split.layer_drag.as_ref().unwrap();
    assert!(drag.base_bitmap.is_none(), "单层预览拖动不需要合成底图");
    // 每画布像素 5 屏幕像素：左移 10 → 偏移 (-2, 0)。
    app.update_layer_split_drag((40.0, 50.0), 5.0, 5.0);
    assert_eq!(app.layer_split.layer_drag.as_ref().unwrap().offset, (-2, 0));
    app.finish_layer_split_drag();
    let fg_layer = &app.layer_split.layers[fg_index];
    let alpha_at = |x: u32, y: u32| fg_layer.rgba[((y * mw + x) * 4 + 3) as usize];
    assert_eq!(alpha_at(9, 6), 255, "单层预览拖动同样应平移图层像素");
    assert_eq!(alpha_at(18, 6), 0, "左移 2 像素后原右边缘应清空");

    // 未移动（点击选中）也会清理会话，不改像素。
    let before: Vec<u8> = app.layer_split.layers[fg_index].rgba.clone();
    assert!(app.begin_layer_split_drag((10.0, 10.0), (9.0, 6.0)));
    app.update_layer_split_drag((10.0, 10.0), 5.0, 5.0);
    app.finish_layer_split_drag();
    assert!(app.layer_split.layer_drag.is_none());
    assert_eq!(app.layer_split.layers[fg_index].rgba, before);

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn layer_split_result_preview_mouse_drag_moves_topmost_layer() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-ls-drag".into(),
        name: "Gemini 官方".into(),
        kind: "Gemini".into(),
        base_url: "https://generativelanguage.googleapis.com".into(),
        model: "gemini-nano-banana-3".into(),
        models: vec!["gemini-nano-banana-3".into()],
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into()],
        max_concurrency: 3,
    }];
    test.app.page = Page::LayerSplit;
    for _ in 0..3 {
        test.frame();
    }
    let (mw, mh) = (24_u32, 16_u32);
    let png = layers::encode_png(mw, mh, &[10, 20, 30, 255].repeat((mw * mh) as usize)).unwrap();
    test.app
        .set_layer_split_source_bytes(png, "场景.png".into(), Some(PathBuf::from("场景.png")))
        .unwrap();
    let mut fg_rgba = vec![0_u8; (mw * mh * 4) as usize];
    for y in 4..12 {
        for x in 8..16 {
            let off = ((y * mw + x) * 4) as usize;
            fg_rgba[off..off + 4].copy_from_slice(&[220, 50, 50, 255]);
        }
    }
    let bg = layers::SplitLayer::new(
        "背景".into(),
        true,
        true,
        mw,
        mh,
        [30, 40, 60, 255].repeat((mw * mh) as usize),
        0,
    );
    let fg = layers::SplitLayer::new("扇子".into(), true, false, mw, mh, fg_rgba, 0);
    let fg_id = fg.id.clone();
    let session_id = test.app.layer_split.session_id;
    test.app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![bg, fg]),
    });
    for _ in 0..3 {
        test.frame();
    }
    let result_pt = test
        .matching_points(main, "分层结果预览")
        .first()
        .map(|(pt, _)| *pt)
        .expect("右侧分层结果预览区域");

    // 在右侧预览按住前景块中心向右拖动：应移动「扇子」图层而不是平移视图。
    test.drag_in(main, result_pt, (result_pt.0 + 60.0, result_pt.1));
    for _ in 0..3 {
        test.frame();
    }
    assert!(
        test.app.layer_split.layer_drag.is_none(),
        "松手后应结束图层拖动"
    );
    assert_eq!(
        test.app.layer_split.result_view.pan_x, 0.0,
        "不应平移结果视图"
    );
    let fg_layer = test
        .app
        .layer_split
        .layers
        .iter()
        .find(|layer| layer.id == fg_id)
        .expect("前景图层");
    assert_eq!(
        test.app.layer_split.selected_layer_id.as_deref(),
        Some(fg_id.as_str()),
        "拖动时同步选中该图层"
    );
    assert!(
        test.app.layer_split.status.contains("已移动图层「扇子」"),
        "状态栏应提示已移动图层：{}",
        test.app.layer_split.status
    );
    // 8×8 前景块整体右移（dx > 0、dy = 0），不缩放不丢失像素。
    let mut min_x = u32::MAX;
    let mut max_x = 0;
    let mut min_y = u32::MAX;
    let mut max_y = 0;
    let mut opaque = 0;
    for (index, px) in fg_layer.rgba.chunks_exact(4).enumerate() {
        if px[3] > 0 {
            opaque += 1;
            let x = index as u32 % mw;
            let y = index as u32 / mw;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    assert_eq!(opaque, 64, "移动后前景块仍应是 64 个像素");
    assert!(min_x > 8, "整块应向右移动：x 范围 {min_x}..={max_x}");
    assert_eq!((max_x - min_x + 1, max_y - min_y + 1), (8, 8));
    assert_eq!((min_y, max_y), (4, 11), "仅横向拖动不应改变纵向位置");
    // 背景层不受影响。
    assert!(
        test.app.layer_split.layers[0]
            .rgba
            .chunks_exact(4)
            .all(|px| px == [30, 40, 60, 255])
    );

    // 拖动后仍可正常单层预览并返回合成。
    test.click_label(main, "单层");
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.layer_split.preview_mode, LayerPreviewMode::Single);
    test.click_label(main, "查看合成");
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(
        test.app.layer_split.preview_mode,
        LayerPreviewMode::Composite
    );

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn placeholder_images_are_rejected_for_generation_and_layer_split() {
    use crate::layers::build_scene_layers;
    use crate::layers::encode_png;
    use crate::layers::is_placeholder_dimensions;
    use crate::layers::placeholder_image_error;

    let placeholder = encode_png(8, 6, &[180_u8; 4].repeat(48)).unwrap();
    assert!(is_placeholder_dimensions(8, 6));
    assert!(placeholder_image_error(&placeholder).is_some());
    let valid = encode_png(48, 36, &[40, 120, 200, 255].repeat(48 * 36)).unwrap();
    assert!(placeholder_image_error(&valid).is_none());

    // 分层结果里混入极小占位图应直接报错，而不是当作图层继续处理。
    let dir =
        std::env::temp_dir().join(format!("lumen-layer-placeholder-{}", uuid::Uuid::new_v4()));
    let err = build_scene_layers(
        vec![
            crate::api::ImageResult {
                bytes: valid.clone(),
                mime_type: "image/png".into(),
            },
            crate::api::ImageResult {
                bytes: placeholder.clone(),
                mime_type: "image/png".into(),
            },
        ],
        &dir,
        "",
    )
    .expect_err("占位图应导致拆层失败");
    assert!(err.contains("占位图"), "错误信息应点明占位图：{err}");
    let _ = fs::remove_dir_all(&dir);

    // 工作台生图同样忽略占位图：不写文件、不写生成记录，并给出失败原因。
    let root = std::env::temp_dir().join(format!("lumen-gen-placeholder-{}", uuid::Uuid::new_v4()));
    let mut app = crate::app::state::Workbench::new(root.clone());
    let out_dir = root.join("out");
    app.apply_generation(crate::studio::generation::GenerationOutcome {
        result: Ok(vec![crate::api::ImageResult {
            bytes: placeholder,
            mime_type: "image/png".into(),
        }]),
        prompt: "占位图测试".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: out_dir.clone(),
    });
    assert!(app.studio_paths.is_empty(), "占位图不应进入工作台结果");
    assert!(
        app.db.load_history("", "全部").is_empty(),
        "占位图不应写入生成记录"
    );
    assert!(
        app.generation_status
            .as_deref()
            .unwrap_or_default()
            .contains("占位图"),
        "状态应提示占位图：{:?}",
        app.generation_status
    );
    assert_eq!(
        fs::read_dir(&out_dir).map(|it| it.count()).unwrap_or(0),
        0,
        "占位图不应写入保存目录"
    );
    // 正常图片仍可正常保存。
    app.apply_generation(crate::studio::generation::GenerationOutcome {
        result: Ok(vec![crate::api::ImageResult {
            bytes: valid,
            mime_type: "image/png".into(),
        }]),
        prompt: "正常图".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: out_dir.clone(),
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].is_file());
    let _ = fs::remove_dir_all(&root);
}

fn wait_for_layer_split_task_save(test: &mut CanvasTest, expected: usize) {
    for _ in 0..400 {
        test.frame();
        if test.app.layer_split.tasks.len() >= expected
            && !test.app.layer_split.task_save_busy
            && !test.app.layer_split.task_save_pending
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "等待智能分层任务保存超时：tasks={} busy={} pending={}",
        test.app.layer_split.tasks.len(),
        test.app.layer_split.task_save_busy,
        test.app.layer_split.task_save_pending
    );
}

#[test]
fn layer_split_tasks_persist_to_disk_and_can_be_reopened_from_history() {
    use crate::layer_split::LayerSplitRightTab;
    use crate::layer_split::tasks::load_task;

    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.page = Page::LayerSplit;
    test.app.show_settings = false;
    for _ in 0..2 {
        test.frame();
    }

    let (w, h) = (24_u32, 16_u32);
    let source_png =
        layers::encode_png(w, h, &[70, 120, 190, 255].repeat((w * h) as usize)).unwrap();
    test.app
        .set_layer_split_source_bytes(
            source_png,
            "海报原图.png".into(),
            Some(PathBuf::from("海报原图.png")),
        )
        .unwrap();
    let mut fg_rgba = vec![0_u8; (w * h * 4) as usize];
    for y in 4..12 {
        for x in 8..16 {
            let off = ((y * w + x) * 4) as usize;
            fg_rgba[off..off + 4].copy_from_slice(&[220, 60, 60, 255]);
        }
    }
    let bg = layers::SplitLayer::new(
        "背景（已补全）".into(),
        true,
        true,
        w,
        h,
        [30, 40, 60, 255].repeat((w * h) as usize),
        0,
    );
    let fg = layers::SplitLayer::new("扇子".into(), true, false, w, h, fg_rgba, 0);
    let session_id = test.app.layer_split.session_id;
    test.app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![bg, fg]),
    });

    // 保存完成后自动出现在历史任务列表。
    wait_for_layer_split_task_save(&mut test, 1);
    assert_eq!(test.app.layer_split.tasks.len(), 1);
    let first = test.app.layer_split.tasks[0].clone();
    assert_eq!(first.source_name, "海报原图.png");
    assert_eq!(first.layer_count, 2);
    assert_eq!((first.width, first.height), (w, h));
    assert!(first.thumb.is_some(), "任务应生成缩略图");
    let task_dir = first.dir.clone();
    assert_eq!(
        task_dir.parent(),
        Some(test.app.layer_split_storage_dir().as_path())
    );
    assert!(task_dir.join("task.json").is_file(), "应写入 task.json");
    assert!(task_dir.join("source.png").is_file(), "应保存原图");
    assert!(task_dir.join("thumb.png").is_file(), "应保存缩略图");
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(task_dir.join("task.json")).unwrap()).unwrap();
    assert_eq!(meta["layers"].as_array().unwrap().len(), 2);
    assert_eq!(meta["source_name"], "海报原图.png");

    // 「任务记录」页签列出任务（原图名 + 尺寸/图层数）。
    test.click_label(main, "任务记录");
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.layer_split.right_tab, LayerSplitRightTab::Tasks);
    assert!(!test.matching_points(main, "历史任务（1）").is_empty());
    assert!(!test.matching_points(main, "海报原图.png").is_empty());

    // 换一张新图后再点击历史任务：恢复上次的原图与分层结果。
    let other = layers::encode_png(w, h, &[20, 200, 90, 255].repeat((w * h) as usize)).unwrap();
    test.app
        .set_layer_split_source_bytes(other, "另一张.png".into(), None)
        .unwrap();
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.layer_split.layers.is_empty());
    assert!(!test.matching_points(main, "原图预览").is_empty());
    assert!(test.matching_points(main, "分层结果预览").is_empty());
    test.click_label(main, "任务记录");
    for _ in 0..2 {
        test.frame();
    }
    test.click_label(main, "海报原图.png");
    for _ in 0..3 {
        test.frame();
    }
    assert_eq!(
        test.app.layer_split.right_tab,
        LayerSplitRightTab::Layers,
        "载入任务后应回到图层栈便于继续编辑"
    );
    assert_eq!(test.app.layer_split.source_name, "海报原图.png");
    assert_eq!(test.app.layer_split.source_size, (w, h));
    assert_eq!(test.app.layer_split.layers.len(), 2);
    assert_eq!(test.app.layer_split.layers[1].name, "扇子");
    assert_eq!(
        test.app
            .layer_split
            .current_task
            .as_ref()
            .map(|t| t.id.as_str()),
        Some(first.id.as_str())
    );
    assert!(!test.matching_points(main, "原图预览").is_empty());
    assert!(!test.matching_points(main, "分层结果预览").is_empty());
    assert_eq!(
        test.app.layer_split.preview_mode,
        LayerPreviewMode::Composite
    );

    // 编辑（改名 + 隐藏 + 拖动前景）回写同一任务，不产生重复任务记录。
    test.app.layer_split.layers[0].name = "改名为背景".into();
    test.app.layer_split.layers[1].visible = false;
    assert!(test.app.begin_layer_split_drag((10.0, 10.0), (10.0, 6.0)));
    test.app.update_layer_split_drag((18.0, 10.0), 2.0, 2.0);
    test.app.finish_layer_split_drag();
    wait_for_layer_split_task_save(&mut test, 1);
    assert_eq!(
        test.app.layer_split.tasks.len(),
        1,
        "编辑应更新同一任务而非新增"
    );
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(task_dir.join("task.json")).unwrap()).unwrap();
    assert_eq!(meta["layers"][0]["name"], "改名为背景");
    assert_eq!(meta["layers"][1]["visible"], false);
    let reloaded = load_task(&task_dir).expect("从磁盘重载任务");
    assert_eq!(reloaded.layers.len(), 2);
    assert_eq!(reloaded.layers[0].name, "改名为背景");
    assert!(!reloaded.layers[1].visible);
    assert_eq!(
        reloaded.layers[1].rgba[((6 * w + 12) * 4 + 3) as usize],
        255,
        "拖动后的位置应写入任务 PNG"
    );

    // 再拆一次得到新任务：历史列表保留两次任务，第一次任务文件不被覆盖。
    let session_id = test.app.layer_split.session_id;
    let bg2 = layers::SplitLayer::new(
        "新背景".into(),
        true,
        true,
        w,
        h,
        [10, 20, 30, 255].repeat((w * h) as usize),
        0,
    );
    let fg2 = layers::SplitLayer::new(
        "新素材".into(),
        true,
        false,
        w,
        h,
        [220, 60, 60, 255].repeat((w * h) as usize),
        0,
    );
    test.app.apply_layer_split_outcome(LayerSplitOutcome {
        job: LayerSplitJob::Scene { session_id },
        result: Ok(vec![bg2, fg2]),
    });
    wait_for_layer_split_task_save(&mut test, 2);
    assert_eq!(
        test.app.layer_split.tasks.len(),
        2,
        "每次拆层任务都应独立保存"
    );
    let second = test
        .app
        .layer_split
        .tasks
        .iter()
        .find(|task| task.id != first.id)
        .expect("第二个任务")
        .clone();
    assert_ne!(second.id, first.id);
    let old_meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(task_dir.join("task.json")).unwrap()).unwrap();
    assert_eq!(old_meta["layers"][0]["name"], "改名为背景");
    assert!(second.dir.join("task.json").is_file());

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}
