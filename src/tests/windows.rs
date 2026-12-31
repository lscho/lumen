use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::delete::DeleteTarget;
use crate::app::window_spec::canvas_ai_window_id;
use crate::app::window_spec::category_form_window_id;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::app::window_spec::interface_form_window_id;
use crate::app::window_spec::key_dialog_window_id;
use crate::app::window_spec::preview_window_id;
use crate::app::window_spec::project_form_window_id;
use crate::app::window_spec::redraw_window_id;
use crate::app::window_spec::secondary_window_ids;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::settings_window_options;
use crate::app::window_spec::template_editor_window_id;
use crate::app::window_spec::template_picker_window_id;
use crate::app::window_spec::update_dialog_window_id;
use crate::canvas::CanvasAi;
use crate::projects::model::ProjectFormMode;
use crate::redraw::LocalRedrawMode;
use cpui::Key;
use cpui::Shortcut;

#[test]
fn canvas_page_uses_shared_topbar_navigation_and_opens_settings_window() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    test.frame();
    test.frame();

    // 点击画布右侧空白处保持当前画布页（避开随字体宽度变化的左上角项目工具栏）。
    test.click((1200.0, 800.0));
    assert!(test.app.page == Page::Canvas);
    assert!(!test.app.show_settings);

    // 顶栏文字按钮按可访问标签点击，避免不同平台字体度量差异导致坐标偏移。
    let win = cpui::Window::MAIN;
    test.click_label(win, "工作台");
    assert!(test.app.page == Page::Studio);
    test.frame();
    test.click_label(win, "无限画布");
    assert!(test.app.page == Page::Projects);
    test.frame();

    test.click((1393.0, 35.0));
    assert!(test.app.show_settings);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(settings_window_id()));

    // 关闭设置窗口后再次按 ⌘, 快捷键重新打开。
    test.key_in(settings_window_id(), Key::Escape);
    assert!(!test.app.show_settings);
    assert!(!test.is_open(settings_window_id()));
    test.shortcut_in(cpui::Window::MAIN, Shortcut::command(','));
    assert!(test.app.show_settings);
    assert!(test.is_open(settings_window_id()));
}

#[test]
fn settings_native_window_has_no_top_right_close_button_and_isolates_key_window() {
    let options = settings_window_options();
    assert!(options.integrated_title_bar);
    assert!(options.resizable);
    assert!(options.parent.is_none());
    assert_eq!(options.size, (940.0, 680.0));
    assert_eq!(options.min_size, Some((820.0, 560.0)));

    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let win = settings_window_id();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(win));

    // 右上角原 X 按钮位置点击不再关闭窗口。
    test.click_in(win, (911.0, 28.0));
    assert!(test.app.show_settings);
    assert!(test.is_open(win));

    // 侧栏分区切换正常。
    test.click_label(win, "通用");
    assert_eq!(test.app.settings_section, "通用");

    // API Key 是独立原生窗口（.parent(settings)）：Esc 只关闭 API Key 窗口本身。
    test.app.key_channel_id = "missing-id".into();
    test.app.key_value = "sk-test".into();
    test.app.show_key_dialog = true;
    for _ in 0..2 {
        test.frame();
    }
    let key_win = key_dialog_window_id();
    assert!(test.is_open(key_win));
    let key_opts = test.app.window_options(key_win);
    assert_eq!(key_opts.parent, Some(win));

    // API Key 窗口内容无右上角关闭按钮。
    test.click_in(key_win, (435.0, 12.0));
    assert!(test.app.show_key_dialog);
    test.key_in(key_win, Key::Escape);
    assert!(!test.app.show_key_dialog);
    assert!(!test.is_open(key_win));
    assert!(test.app.show_settings);
    assert!(test.is_open(win));

    // 打开 API Key 窗口后通过系统红灯关闭设置窗口：级联关闭子窗口并同步标志。
    test.app.show_key_dialog = true;
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(key_win));
    test.close_via_system(win);
    assert!(!test.app.show_settings);
    assert!(!test.app.show_key_dialog);
    assert!(!test.is_open(win));
    assert!(!test.is_open(key_win));
}

#[test]
fn all_dialog_windows_are_native_windows_and_close_via_esc_not_top_right_x() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let ids = secondary_window_ids();
    assert_eq!(ids.len(), 12);

    seed_selected_node_with_bitmap(&mut test);
    // 逐一以最小合法状态打开每个原生弹窗窗口。
    let bitmap = test_bitmap();
    for id in ids {
        if id == settings_window_id() {
            test.app.show_settings = true;
        } else if id == redraw_window_id() {
            test.app.begin_local_redraw(LocalRedrawMode::Local);
        } else if id == project_form_window_id() {
            test.app.open_project_form(ProjectFormMode::Create);
        } else if id == template_editor_window_id() {
            test.app.begin_template_editor(None);
        } else if id == template_picker_window_id() {
            test.app.show_template = true;
        } else if id == category_form_window_id() {
            test.app.open_category_form(None);
        } else if id == key_dialog_window_id() {
            test.app.show_settings = true;
            test.app.show_key_dialog = true;
        } else if id == interface_form_window_id() {
            test.app.show_settings = true;
            test.app.open_interface_form(None);
        } else if id == confirm_dialog_window_id() {
            test.app
                .request_delete(DeleteTarget::Category("场景改图".into()));
        } else if id == preview_window_id() {
            test.app.preview_item = Some((bitmap.clone(), "预览测试".into()));
        } else if id == canvas_ai_window_id() {
            test.app.canvas_ai = CanvasAi::Variation;
            test.app.show_canvas_ai = true;
        } else if id == update_dialog_window_id() {
            test.app.update_dialog_parent = cpui::Window::MAIN;
            test.app.show_update_dialog = true;
        }
        for _ in 0..2 {
            test.frame();
        }
        assert!(test.is_open(id), "原生窗口未打开: {id:?}");
        let options = test.app.window_options(id);
        assert!(
            options.decorations,
            "所有原生弹窗必须带系统窗口装饰: {id:?}"
        );

        // 所有窗口内部均不存在任何「关闭」类自绘按钮（统一用系统原生窗口按钮）。
        assert!(
            test.matching_points(id, "关闭").is_empty(),
            "窗口内出现自绘关闭按钮: {id:?}"
        );
        assert!(
            test.matching_points(id, "关闭预览").is_empty(),
            "窗口内出现自绘关闭预览按钮: {id:?}"
        );

        // 点击内容右上角非工具按钮位置不会关闭窗口（选择模板窗口右上角是业务按钮「新建模板」，避开它）。
        let probe = if id == template_picker_window_id() {
            (options.size.0 - 22.0, 58.0)
        } else {
            (options.size.0 - 22.0, 26.0)
        };
        test.click_in(id, probe);
        assert!(test.is_open(id), "右上角出现非原生关闭行为: {id:?}");
    }
}

#[test]
fn interface_form_window_opens_from_list_and_isolates_escape_and_parent_close() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings_win = settings_window_id();
    let form_win = interface_form_window_id();
    test.app.settings_section = "接口".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(settings_win));
    assert!(!test.is_open(form_win));

    // 从设置页接口列表点击「添加接口」打开原生表单弹窗。
    test.click_label(settings_win, "添加接口");
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.show_interface_form);
    assert!(test.is_open(form_win));
    assert_eq!(test.app.window_options(form_win).parent, Some(settings_win));

    // Esc 只关闭接口表单窗口，父设置窗口保持打开。
    test.key_in(form_win, Key::Escape);
    assert!(!test.app.show_interface_form);
    assert!(!test.is_open(form_win));
    assert!(test.app.show_settings);
    assert!(test.is_open(settings_win));

    // 再次打开表单弹窗后通过系统红灯关闭设置窗口：级联关闭表单并同步内部状态。
    test.click_label(settings_win, "添加接口");
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(form_win));
    test.close_via_system(settings_win);
    assert!(!test.app.show_settings);
    assert!(!test.app.show_interface_form);
    assert!(!test.is_open(settings_win));
    assert!(!test.is_open(form_win));
}

#[test]
fn closing_main_window_closes_all_dialog_windows_and_requests_quit() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    seed_selected_node_with_bitmap(&mut test);
    test.app.show_settings = true;
    test.app.begin_local_redraw(LocalRedrawMode::Local);
    test.app.open_category_form(None);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.slots.len() >= 3);

    test.close_via_system(cpui::Window::MAIN);
    assert!(test.quit_requested);
    assert!(test.slots.is_empty());
    assert!(!test.app.show_settings);
    assert!(!test.app.show_local_redraw);
    assert!(!test.app.category_form_open);
}
