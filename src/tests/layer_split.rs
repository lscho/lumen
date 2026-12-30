use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerSplitJob;
use crate::layer_split::LayerSplitOutcome;
use crate::layers;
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
