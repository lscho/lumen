use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::app::config::default_channel_granularities;
use crate::app::delete::DeleteTarget;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::app::window_spec::settings_window_id;
use cpui::Key;
use cpui::Shortcut;

#[test]
fn all_deletes_require_native_confirmation() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let confirm_win = confirm_dialog_window_id();

    // 1. 分类删除：点击垃圾桶只弹确认窗口，确认前不删除；「取消」与 Esc 均不删除，确认后才删除。
    seed_prompt_library_fixtures(&mut test.app);
    test.app.page = Page::Prompts;
    for _ in 0..2 {
        test.frame();
    }
    let cats_before = test.app.store.state.prompt_categories.clone();
    let templates_count_before = test.app.store.state.templates.len();
    let templates_names_before: Vec<String> = test
        .app
        .store
        .state
        .templates
        .iter()
        .map(|t| t.name.clone())
        .collect();
    // 第一个「删除分类」按钮属于第一个自定义分类（场景改图）。
    test.click_label(main, "删除分类");
    assert_eq!(test.app.store.state.prompt_categories, cats_before);
    assert_eq!(test.app.store.state.templates.len(), templates_count_before);
    assert_eq!(
        test.app
            .store
            .state
            .templates
            .iter()
            .map(|t| &t.name)
            .collect::<Vec<_>>(),
        templates_names_before.iter().collect::<Vec<_>>()
    );
    assert!(test.is_open(confirm_win));
    assert_eq!(
        test.app.pending_delete,
        Some(DeleteTarget::Category("场景改图".into()))
    );

    test.click_label(confirm_win, "取消");
    assert!(test.app.pending_delete.is_none());
    assert!(!test.is_open(confirm_win));
    assert_eq!(test.app.store.state.prompt_categories, cats_before);

    test.click_label(main, "删除分类");
    test.key_in(confirm_win, Key::Escape);
    assert_eq!(test.app.store.state.prompt_categories, cats_before);
    assert!(!test.is_open(confirm_win));

    test.click_label(main, "删除分类");
    test.click_label(confirm_win, "确认删除");
    assert!(
        !test
            .app
            .store
            .state
            .prompt_categories
            .contains(&"场景改图".into())
    );
    assert_eq!(test.app.store.state.templates.len(), templates_count_before);
    assert!(!test.is_open(confirm_win));

    // 2. 模板删除：点击模板卡片垃圾桶 → 确认前模板保留 → Enter 确认后删除。
    test.app.page = Page::Prompts;
    let templates_before = test.app.store.state.templates.len();
    test.frame();
    test.click_label(main, "删除模板");
    assert_eq!(test.app.store.state.templates.len(), templates_before);
    assert!(test.is_open(confirm_win));
    assert!(matches!(
        test.app.pending_delete,
        Some(DeleteTarget::Template(_))
    ));
    test.key_in(confirm_win, Key::Enter);
    assert_eq!(test.app.store.state.templates.len(), templates_before - 1);
    assert!(!test.is_open(confirm_win));

    // 3. 接口删除：在设置原生窗口内点击「删除」→ 确认前接口保留，确认后才删除且设置窗口保持打开。
    test.app.store.state.channels.push(Channel {
        id: "ch-to-delete".into(),
        name: "待删除接口".into(),
        kind: "OpenAI".into(),
        base_url: "https://api.example.test/v1".into(),
        model: "gpt-image-1".into(),
        models: Vec::new(),
        enabled: true,
        protocol: "openai_compatible".into(),
        granularities: default_channel_granularities(),
        max_concurrency: 3,
    });
    test.app.settings_section = "接口".into();
    test.app.settings_query = "待删除接口".into();
    test.app.show_settings = true;
    for _ in 0..2 {
        test.frame();
    }
    let settings_win = settings_window_id();
    // 接口卡片位于设置内容滚动区下方，先向下滚动直到「删除」按钮进入可见区域再点击。
    for _ in 0..10 {
        let y = test
            .matching_points(settings_win, "删除")
            .first()
            .map(|(p, _)| p.1);
        if let Some(y) = y
            && y > 110.0
            && y < 640.0
        {
            break;
        }
        test.scroll_in(settings_win, (640.0, 420.0), 200.0);
    }
    test.click_label(settings_win, "删除");
    assert!(
        test.app
            .store
            .state
            .channels
            .iter()
            .any(|c| c.id == "ch-to-delete")
    );
    assert!(test.is_open(confirm_win));
    test.click_label(confirm_win, "确认删除");
    assert!(
        !test
            .app
            .store
            .state
            .channels
            .iter()
            .any(|c| c.id == "ch-to-delete")
    );
    assert!(test.app.show_settings);
    assert!(test.is_open(settings_win));
    test.key_in(settings_win, Key::Escape);
    assert!(!test.app.show_settings);

    // 4. 画布节点删除：选中节点按 Delete → 弹确认窗口，节点保留 → 确认后移除 → ⌘Z 撤销恢复。
    test.app.page = Page::Canvas;
    test.app.canvas_scene = fixture_canvas_scene();
    test.frame();
    // 先点击画布空白处让画布（而非输入框）获得焦点。
    test.click((70.0, 560.0));
    test.app
        .canvas_scene
        .set_selection_ids(vec![test.app.canvas_scene.nodes[0].id.clone()]);
    let nodes_before = test.app.canvas_scene.nodes.len();
    let image_files_before = count_files_recursive(&test.app.current_assets_dir());
    test.key_in(main, Key::Delete);
    assert_eq!(test.app.canvas_scene.nodes.len(), nodes_before);
    assert_eq!(test.app.pending_delete, Some(DeleteTarget::CanvasSelection));
    assert!(test.is_open(confirm_win));

    test.click_label(confirm_win, "取消");
    assert_eq!(test.app.canvas_scene.nodes.len(), nodes_before);

    test.key_in(main, Key::Delete);
    assert!(test.is_open(confirm_win));
    test.key_in(confirm_win, Key::Enter);
    assert_eq!(test.app.canvas_scene.nodes.len(), nodes_before - 1);
    assert!(!test.is_open(confirm_win));
    assert_eq!(
        count_files_recursive(&test.app.current_assets_dir()),
        image_files_before,
        "删除画布节点不应删除磁盘原图"
    );
    test.shortcut_in(main, Shortcut::command('z'));
    assert_eq!(test.app.canvas_scene.nodes.len(), nodes_before);
}
