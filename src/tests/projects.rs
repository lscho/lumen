use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::app::state::Workbench;
use crate::app::window_spec::project_form_window_id;
use crate::canvas::CanvasNode;
use crate::projects::model::PROJECT_FILE_NAME;
use crate::projects::model::ProjectFormMode;
use cpui::Key;
use std::fs;
use uuid::Uuid;

#[test]
fn fresh_start_has_no_preset_studio_canvas_or_history_data() {
    let dir = std::env::temp_dir().join(format!("lumen-clean-start-{}", Uuid::new_v4()));
    let mut app = Workbench::new(dir.clone());

    // 工作台：提示词、参考图、预览批次全部为空。
    assert!(app.prompt.is_empty());
    assert!(app.reference_paths.is_empty());
    assert!(app.reference_bitmaps.is_empty());
    assert!(app.studio_paths.is_empty() && app.studio_bitmaps.is_empty());

    // 提示词库：没有任何预置模板与预置分类，持久化后重新加载仍为空。
    assert!(app.store.state.templates.is_empty());
    assert!(app.store.state.prompt_categories.is_empty());

    // 删除空分类/正常分类后不会自动补出「未分类」占位分类。
    app.store.state.prompt_categories = vec!["临时分类".into()];
    app.delete_prompt_category("临时分类");
    assert!(app.store.state.prompt_categories.is_empty());

    // 无限画布：没有任何预置节点。
    assert!(app.canvas_scene.nodes.is_empty());
    assert!(app.canvas_scene.selected_ids.is_empty());

    // 生成记录：数据库与素材目录都没有预置记录或示例图片。
    assert!(app.db.load_history("", "全部").is_empty());
    assert_eq!(app.db.history_filter_counts(), [0, 0, 0, 0]);
    let assets_dir = dir.join("assets");
    let asset_files = fs::read_dir(&assets_dir)
        .map(|entries| entries.filter_map(Result::ok).count())
        .unwrap_or(0);
    assert_eq!(asset_files, 0, "启动时不应向 assets 目录写入示例图片");
    app.canvas_scene.nodes.push(CanvasNode {
        id: "keep".into(),
        title: "测试".into(),
        kind: "result".into(),
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
        asset_index: 0,
        group_id: None,
        collapsed: false,
    });
    app.sync_canvas_scene();
    drop(app);

    // 重新加载已持久化状态：不会复活默认节点、默认模板或默认分类。
    let reopened = Workbench::new(dir.clone());
    assert_eq!(reopened.canvas_scene.nodes.len(), 1);
    assert!(reopened.store.state.templates.is_empty());
    assert!(reopened.store.state.prompt_categories.is_empty());

    // 未设置密钥点击生成：只提示缺少密钥，绝不伪造本地演示批次写入生成记录或画布。
    let dir2 = std::env::temp_dir().join(format!("lumen-no-key-{}", Uuid::new_v4()));
    let mut app2 = Workbench::new(dir2.clone());
    let channel = Channel {
        id: "no-key-ch".into(),
        name: "无密钥接口".into(),
        kind: "OpenAI 兼容".into(),
        base_url: "https://example.test/v1".into(),
        model: "gpt-image-1".into(),
        models: Vec::new(),
        enabled: true,
        protocol: "openai_compatible".into(),
        granularities: vec!["1K".into()],
        max_concurrency: 3,
    };
    app2.store.state.channels = vec![channel.clone()];
    app2.channel = channel.name.clone();
    app2.generation_mode = 0;
    app2.prompt = "一只猫".into();
    app2.start_generation_with_options(None, None, Some(channel), None);
    assert!(app2.db.load_history("", "全部").is_empty());
    assert_eq!(app2.db.history_filter_counts(), [0, 0, 0, 0]);
    assert!(app2.canvas_scene.nodes.is_empty());
    assert!(app2.studio_paths.is_empty());
    assert!(!app2.generation_busy);
    assert!(
        app2.generation_status
            .as_deref()
            .unwrap_or("")
            .contains("API Key")
    );

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn canvas_projects_create_and_import_in_native_windows() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let win = project_form_window_id();
    let test_root = test.app.store.root.join("project-tests");
    fs::create_dir_all(&test_root).unwrap();
    let non_empty = test_root.join("non-empty");
    fs::create_dir_all(&non_empty).unwrap();
    fs::write(non_empty.join("existing.txt"), b"keep me").unwrap();

    test.app.page = Page::Projects;
    test.frame();
    test.app.open_project_form(ProjectFormMode::Create);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(win));
    assert_eq!(
        test.app.window_options(win).parent,
        Some(cpui::Window::MAIN)
    );

    test.app.project_name_input = "海岛概念项目".into();
    test.app.project_dir_input = non_empty.to_string_lossy().into_owned();
    test.frame();
    test.click_label(win, "创建并打开");
    assert!(test.app.show_project_form);
    assert!(test.is_open(win));
    assert!(test.app.project_form_error.is_some());
    assert!(!non_empty.join(PROJECT_FILE_NAME).exists());

    let empty_dir = test_root.join("empty-project");
    fs::create_dir_all(&empty_dir).unwrap();
    test.app.project_dir_input = empty_dir.to_string_lossy().into_owned();
    test.frame();
    test.click_label(win, "创建并打开");
    assert!(!test.app.show_project_form);
    assert!(!test.is_open(win));
    assert!(test.app.page == Page::Canvas);
    assert!(test.app.active_project.is_some());
    assert!(
        fs::canonicalize(&empty_dir)
            .unwrap()
            .join("project.json")
            .is_file()
    );

    // 导入弹窗也是原生窗口：导入非项目目录报错保留窗口，Esc 关闭。
    test.app.page = Page::Projects;
    test.app.open_project_form(ProjectFormMode::Import);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(win));
    test.app.project_dir_input = non_empty.to_string_lossy().into_owned();
    test.frame();
    test.click_label(win, "导入并打开");
    assert!(test.app.show_project_form);
    assert!(test.app.project_form_error.is_some());
    test.key_in(win, Key::Escape);
    assert!(!test.app.show_project_form);
    assert!(!test.is_open(win));
}
