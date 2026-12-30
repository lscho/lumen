use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::window_spec::category_form_window_id;
use crate::app::window_spec::template_editor_window_id;
use crate::app::window_spec::template_picker_window_id;
use crate::prompts::ALL_TEMPLATES_CATEGORY;
use cpui::Key;

#[test]
fn prompt_library_category_crud_via_native_windows() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let cat_win = category_form_window_id();
    seed_prompt_library_fixtures(&mut test.app);
    test.app.page = Page::Prompts;
    test.frame();
    test.frame();

    // 点击底栏虚线「添加分类」打开独立原生窗口，侧栏不再内嵌输入框。
    test.click_label(cpui::Window::MAIN, "添加分类");
    assert!(test.app.category_form_open);
    assert!(test.app.category_edit_target.is_none());
    assert!(test.is_open(cat_win));
    assert_eq!(
        test.app.window_options(cat_win).parent,
        Some(cpui::Window::MAIN)
    );
    for _ in 0..2 {
        test.frame();
    }

    // autofocus 已聚焦输入框，直接输入文字并点击「添加」。
    test.type_in(cat_win, "人像写真");
    assert_eq!(test.app.category_input, "人像写真");
    test.click_label(cat_win, "添加");
    assert!(!test.app.category_form_open);
    assert!(!test.is_open(cat_win));
    assert!(
        test.app
            .store
            .state
            .prompt_categories
            .contains(&"人像写真".to_string())
    );
    assert_eq!(test.app.prompt_category, "人像写真");

    // 点击「场景改图」文字选中分类。
    test.click_label(cpui::Window::MAIN, "场景改图");
    assert_eq!(test.app.prompt_category, "场景改图");

    // 点击行内「编辑分类」按钮打开编辑分类原生窗口（不切换选中分类）。
    test.click_label(cpui::Window::MAIN, "编辑分类");
    assert_eq!(test.app.category_edit_target.as_deref(), Some("场景改图"));
    assert!(test.is_open(cat_win));
    assert_eq!(test.app.prompt_category, "场景改图");
    test.app.category_input = "场景光影".into();
    test.frame();
    test.click_label(cat_win, "保存");
    assert!(!test.app.category_form_open);
    assert!(!test.is_open(cat_win));
    assert_eq!(test.app.store.state.templates[0].category, "场景光影");
    assert_eq!(test.app.prompt_category, "场景光影");

    // 重名提交失败保留窗口与错误提示，Esc 关闭并清理状态。
    test.app.open_category_form(Some("风格模板"));
    test.app.category_input = "场景光影".into();
    test.app.submit_category_form();
    assert!(test.app.category_form_open);
    assert!(test.app.category_error.is_some());
    for _ in 0..2 {
        test.frame();
    }
    test.key_in(cat_win, Key::Escape);
    assert!(!test.app.category_form_open);
    assert!(test.app.category_error.is_none());
    assert!(!test.is_open(cat_win));
}

#[test]
fn template_editor_and_picker_native_windows() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let editor_win = template_editor_window_id();
    let picker_win = template_picker_window_id();
    seed_prompt_library_fixtures(&mut test.app);
    test.app.page = Page::Studio;
    let model_before = test.app.model.clone();
    let size_before = test.app.size.clone();
    test.frame();

    // 空标题/内容时保存禁用；填入后点击「保存模板」写入并自动关闭原生窗口。
    test.app.begin_template_editor(None);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(editor_win));
    assert_eq!(test.label_clickable(editor_win, "保存模板"), Some(false));
    test.click_label(editor_win, "保存模板");
    assert!(test.app.show_prompt_editor);
    assert!(test.is_open(editor_win));

    test.app.template_name = "夜景氛围".into();
    test.app.template_category = "风格模板".into();
    test.app.template_prompt = "把画面改成夜晚蓝调氛围，灯光柔和。".into();
    test.frame();
    test.click_label(editor_win, "保存模板");
    assert!(!test.app.show_prompt_editor);
    assert!(!test.is_open(editor_win));

    // 新建模板置顶插入列表首位，方便下层列表直接看到。
    let saved = test.app.store.state.templates.first().unwrap().clone();
    assert_eq!(saved.name, "夜景氛围");
    assert_eq!(saved.category, "风格模板");
    assert_eq!(saved.prompt, "把画面改成夜晚蓝调氛围，灯光柔和。");
    let json = serde_json::to_value(&saved).unwrap();
    let mut keys: Vec<String> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .map(str::to_owned)
        .collect();
    keys.sort();
    assert_eq!(keys, vec!["category", "id", "name", "prompt"]);

    // 选择模板原生窗口：左右布局，点击分类筛选右侧列表，点击模板标题填入提示词并关闭窗口。
    test.app.prompt = "原始提示词".into();
    test.app.show_template = true;
    test.app.picker_category = ALL_TEMPLATES_CATEGORY.into();
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(picker_win));
    // 「场景改图」在左侧分类栏与右侧卡片分类标签中都可能出现，选左侧按钮/行位置（x < 220）。
    test.click_in(
        picker_win,
        (95.0, category_row_y_in_picker(&test, "场景改图")),
    );
    assert_eq!(test.app.picker_category, "场景改图");

    let scene_template = test
        .app
        .store
        .state
        .templates
        .iter()
        .find(|t| t.category == "场景改图")
        .expect("场景改图分类下有模板")
        .clone();
    let expected = scene_template.prompt.clone();
    let title_pt = test
        .matching_points(picker_win, &scene_template.name)
        .into_iter()
        .map(|(p, _)| p)
        .find(|(x, _)| *x > 240.0)
        .expect("picker 右侧模板标题");
    test.click_in(picker_win, title_pt);
    assert_eq!(test.app.prompt, expected);
    assert!(!test.app.show_template);
    assert!(!test.is_open(picker_win));
    assert_eq!(test.app.model, model_before);
    assert_eq!(test.app.size, size_before);

    // Esc 关闭选择窗口不修改提示词；分类下拉框展开时第一次 Esc 只收起下拉框。
    test.app.prompt = "保持不变".into();
    test.app.show_template = true;
    for _ in 0..2 {
        test.frame();
    }
    test.key_in(picker_win, Key::Escape);
    assert!(!test.app.show_template);
    assert!(!test.is_open(picker_win));
    assert_eq!(test.app.prompt, "保持不变");

    test.app.begin_template_editor(None);
    for _ in 0..3 {
        test.frame();
    }
    // 下拉框位置：560x470 窗口内标题输入框下方「分类」下拉框。
    let cat_label_y = test.matching_points(editor_win, "分类")[0].0.1;
    test.click_in(editor_win, (280.0, cat_label_y + 38.0));
    test.frame();
    test.frame();
    test.key_in(editor_win, Key::Escape);
    assert!(
        test.app.show_prompt_editor,
        "下拉框展开时第一次 Esc 不应关闭模板窗口"
    );
    assert!(test.is_open(editor_win));
    test.key_in(editor_win, Key::Escape);
    assert!(!test.app.show_prompt_editor);
    assert!(!test.is_open(editor_win));
}

#[test]
fn template_dialogs_stack_in_multiple_layers_and_auto_refresh_picker() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let picker_win = template_picker_window_id();
    let editor_win = template_editor_window_id();
    let cat_win = category_form_window_id();
    seed_prompt_library_fixtures(&mut test.app);
    test.app.page = Page::Studio;
    test.app.picker_category = "场景改图".into();
    test.app.show_template = true;
    test.app.raise_windows.push(picker_win);
    test.ctx.set_window_position(Some((120.0, 80.0)));
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(picker_win));

    // 1) 在「选择提示词模板」点击「新建模板」：不关闭选择窗口，三层（主窗口/选择模板/新建模板）同时显示。
    test.click_label(picker_win, "新建模板");
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.main_open, "主窗口应保持打开");
    assert!(
        test.is_open(picker_win),
        "打开新建模板后选择模板窗口不应关闭"
    );
    assert!(test.app.show_template);
    assert!(test.is_open(editor_win), "新建模板窗口应同时打开");
    assert!(test.app.show_prompt_editor);
    assert_eq!(
        test.app.window_options(editor_win).parent,
        Some(picker_win),
        "新建模板窗口应以选择模板窗口为父窗口"
    );
    assert_eq!(test.app.template_category, "场景改图");

    // 错层定位：避开选择器左侧 220 宽的分类栏，让底层列表分类栏仍可见可点。
    test.win_ctx_mut(picker_win)
        .set_window_position(Some((180.0, 100.0)));
    test.frame();
    test.frame();
    if let Some((ex, ey)) = test.app.window_options(editor_win).position {
        assert!(
            ex >= 180.0 + 220.0,
            "编辑器应避开选择器左侧分类栏: ({ex}, {ey})"
        );
        assert!(ey > 100.0, "编辑器相对选择器向下错位: ({ex}, {ey})");
    } else {
        panic!("子窗口叠放应使用显式错层 position");
    }

    // 2) 四层共存：在新建模板窗口内点「新建分类」，四层（主窗口/选择模板/新建模板/添加分类）同时打开。
    test.click_label(editor_win, "新建分类");
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(cat_win));
    assert!(test.is_open(editor_win));
    assert!(test.is_open(picker_win));
    assert!(test.main_open);
    assert_eq!(test.app.window_options(cat_win).parent, Some(editor_win));
    test.type_in(cat_win, "赛博海报");
    test.click_label(cat_win, "添加");
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.is_open(cat_win), "分类表单提交后应关闭");
    assert!(
        test.is_open(editor_win),
        "添加分类后模板编辑器不应被连带关闭"
    );
    assert!(
        test.is_open(picker_win),
        "添加分类后选择模板窗口不应被连带关闭"
    );
    assert_eq!(test.app.template_category, "赛博海报");

    // 3) 选择器原筛选分类与编辑器所选分类不同：保存后自动切到模板所在分类并显示在右侧列表顶部。
    test.app.picker_category = "构图模板".into();
    test.app.template_name = "雨夜霓虹海报".into();
    test.app.template_prompt = "霓虹灯映照的雨夜街道，电影感海报构图".into();
    for _ in 0..2 {
        test.frame();
    }
    test.click_label(editor_win, "保存模板");
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.is_open(editor_win), "保存成功后编辑器关闭");
    assert!(
        test.is_open(picker_win),
        "保存成功后下层选择模板窗口保持打开"
    );
    assert!(test.main_open);
    assert_eq!(test.app.picker_category, "赛博海报");
    assert_eq!(test.app.store.state.templates[0].name, "雨夜霓虹海报");
    assert_eq!(
        test.app.picker_highlight_id.as_deref(),
        Some(test.app.store.state.templates[0].id.as_str())
    );

    let new_title_points: Vec<(f32, f32)> = test
        .matching_points(picker_win, "雨夜霓虹海报")
        .into_iter()
        .map(|(p, _)| p)
        .filter(|(x, _)| *x > 220.0)
        .collect();
    assert!(
        !new_title_points.is_empty(),
        "选择模板右侧列表应自动显示刚添加的模板"
    );
    let &(tx, ty) = new_title_points
        .iter()
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .unwrap();
    assert!(ty < 200.0, "新模板应位于列表顶部可见区域，ty={ty}");
    test.click_in(picker_win, (tx, ty));
    assert_eq!(test.app.prompt, "霓虹灯映照的雨夜街道，电影感海报构图");
    assert!(!test.is_open(picker_win));

    // 4) 选择器 Esc 关闭时，叠放在它上方的编辑器也一并关闭且不重开。
    test.app.show_template = true;
    test.app.raise_windows.push(picker_win);
    for _ in 0..2 {
        test.frame();
    }
    test.click_label(picker_win, "新建模板");
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(picker_win) && test.is_open(editor_win));
    test.key_in(picker_win, Key::Escape);
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.is_open(picker_win));
    assert!(
        !test.is_open(editor_win),
        "下层选择器关闭后，其上层编辑器不得残留或重开"
    );
    assert!(!test.app.show_prompt_editor);

    // 5) 系统红灯关闭选择器同样级联关闭编辑器。
    test.app.show_template = true;
    test.app.raise_windows.push(picker_win);
    for _ in 0..2 {
        test.frame();
    }
    test.click_label(picker_win, "新建模板");
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(picker_win) && test.is_open(editor_win));
    test.close_via_system(picker_win);
    assert!(!test.is_open(picker_win) && !test.is_open(editor_win));
    assert!(!test.app.show_template && !test.app.show_prompt_editor);
}
