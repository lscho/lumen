use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::AppState;
use crate::app::config::Channel;
use crate::app::config::sanitize_granularities;
use crate::settings::widgets::toggle_granularity_in_list;
use crate::studio::ratio::aspect_ratio_from_size;
use crate::studio::ratio::custom_ratio_label;
use crate::studio::ratio::dimensions_for_ratio_resolution_custom;
use crate::studio::ratio::migrate_custom_ratio_parts;
use crate::studio::ratio::size_display_text;
use cpui::Key;

#[test]
fn ratio_dimensions_and_granularity_helpers_cover_presets_custom_and_legacy() {
    assert_eq!(
        dimensions_for_ratio_resolution_custom("1:1", "1", "1", "1K"),
        "1024x1024"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("3:4", "1", "1", "1K"),
        "768x1024"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("16:9", "1", "1", "1K"),
        "1024x576"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("21:9", "1", "1", "1K"),
        "1024x432"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("9:21", "1", "1", "1K"),
        "432x1024"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("9:16", "1", "1", "2K"),
        "1152x2048"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("1:1", "1", "1", "4K"),
        "4096x4096"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("1:1", "1", "1", "8K"),
        "8192x8192"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("custom", "5", "4", "1K"),
        "1024x816"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("custom", "5", "4", "2K"),
        "2048x1632"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("custom", "", "abc", "2K"),
        "2048x2048"
    );
    assert_eq!(
        dimensions_for_ratio_resolution_custom("auto", "1", "1", "4K"),
        "auto"
    );

    assert_eq!(custom_ratio_label("4", "2"), "2:1");
    assert_eq!(custom_ratio_label("5", "4"), "5:4");
    assert_eq!(
        migrate_custom_ratio_parts("1536", "1024"),
        ("3".into(), "2".into())
    );
    assert_eq!(
        migrate_custom_ratio_parts("1024", "1024"),
        ("1".into(), "1".into())
    );
    assert_eq!(
        migrate_custom_ratio_parts("5", "4"),
        ("5".into(), "4".into())
    );

    assert_eq!(aspect_ratio_from_size("1024 × 432"), "21:9");
    assert_eq!(aspect_ratio_from_size("432x1024"), "9:21");
    assert_eq!(aspect_ratio_from_size("auto"), "auto");
    assert_eq!(aspect_ratio_from_size("1024x816"), "custom");
    assert_eq!(size_display_text("auto"), "自动尺寸");
    assert_eq!(size_display_text("768x1024"), "768 × 1024");

    assert_eq!(
        sanitize_granularities(&["4k".into(), "2K".into(), "4K".into()]),
        vec!["2K".to_string(), "4K".to_string()]
    );
    let mut list = vec!["1K".to_string()];
    toggle_granularity_in_list(&mut list, "1K");
    assert_eq!(list, vec!["1K".to_string()], "至少保留一种粒度");
    toggle_granularity_in_list(&mut list, "4K");
    toggle_granularity_in_list(&mut list, "2K");
    assert_eq!(
        list,
        vec!["1K".to_string(), "2K".to_string(), "4K".to_string()]
    );
    toggle_granularity_in_list(&mut list, "1K");
    assert_eq!(list, vec!["2K".to_string(), "4K".to_string()]);

    // 旧版 JSON 没有 granularities 字段、自定义比例字段名为 last_custom_width/height（像素值）时平滑迁移。
    let legacy_channel: Channel = serde_json::from_value(serde_json::json!({
        "id": "legacy",
        "name": "旧接口",
        "kind": "OpenAI 兼容",
        "base_url": "https://example.test/v1",
        "model": "gpt-image-1",
        "enabled": true
    }))
    .unwrap();
    assert_eq!(
        legacy_channel.supported_granularities(),
        vec!["1K", "2K", "4K", "8K"]
    );
    let legacy_state: AppState = serde_json::from_value(serde_json::json!({
        "templates": [],
        "last_prompt": "",
        "last_model": "m",
        "last_size": "1536x1024",
        "last_quantity": "1 张",
        "last_custom_width": "1536",
        "last_custom_height": "1024"
    }))
    .unwrap();
    assert_eq!(legacy_state.last_custom_ratio_w, "1536");
    assert_eq!(
        migrate_custom_ratio_parts(
            &legacy_state.last_custom_ratio_w,
            &legacy_state.last_custom_ratio_h
        ),
        ("3".to_string(), "2".to_string())
    );
}

#[test]
fn studio_ratio_and_dynamic_granularity_controls_update_size_and_layout() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![
        Channel {
            id: "ch-a".into(),
            name: "接口A".into(),
            kind: "Gemini 原生".into(),
            base_url: "https://example.test".into(),
            model: "gemini-nano-banana-3".into(),
            models: Vec::new(),
            enabled: true,
            protocol: "gemini_native".into(),
            granularities: vec!["1K".into(), "2K".into()],
            max_concurrency: 3,
        },
        Channel {
            id: "ch-b".into(),
            name: "接口B".into(),
            kind: "OpenAI 兼容".into(),
            base_url: "https://example.test/v1".into(),
            model: "gpt-image-1".into(),
            models: Vec::new(),
            enabled: true,
            protocol: "openai_compatible".into(),
            granularities: vec!["2K".into(), "4K".into()],
            max_concurrency: 3,
        },
    ];
    test.app.channel = "接口A".into();
    test.app.page = Page::Studio;
    test.app.generation_mode = 0;
    test.app.set_aspect_ratio("1:1");
    test.app.set_resolution("1K");
    test.frame();

    // 接口A仅支持 1K/2K：只显示这两档粒度，不显示 4K/8K，比例右侧不再挂像素而是分辨率右侧显示像素。
    ensure_studio_label_visible(&mut test, "画面比例");
    assert!(studio_panel_point(&test, "1K").is_some());
    assert!(studio_panel_point(&test, "2K").is_some());
    assert!(test.matching_points(main, "4K").is_empty());
    assert!(test.matching_points(main, "8K").is_empty());
    assert!(!test.matching_points(main, "1024 × 1024 px").is_empty());

    // 点击 3:4 比例卡片 → 尺寸按 1K 计算为 768x1024。
    click_studio_label(&mut test, "3:4");
    assert_eq!(test.app.aspect_ratio, "3:4");
    assert_eq!(test.app.size, "768x1024");
    assert!(
        studio_panel_point(&test, "2K").is_some(),
        "切换比例后分辨率卡片仍在"
    );

    // 点击 2K 粒度卡片 → 尺寸变为 1536x2048。
    click_studio_label(&mut test, "2K");
    assert_eq!(test.app.resolution, "2K");
    assert_eq!(test.app.size, "1536x2048");

    // 选择「自定义」：比例网格中出现内联 W : H 输入框，右侧是比例值而非分辨率像素。
    click_studio_label(&mut test, "自定义");
    assert_eq!(test.app.aspect_ratio, "custom");
    ensure_studio_label_visible(&mut test, "自定义比例宽");
    let w_pt = studio_panel_point(&test, "自定义比例宽").expect("自定义比例宽输入框");
    let h_pt = studio_panel_point(&test, "自定义比例高").expect("自定义比例高输入框");
    let auto_pt = studio_panel_point(&test, "自动").expect("自动比例按钮");
    assert!(
        w_pt.0 > 120.0 && h_pt.0 > w_pt.0,
        "W 与 H 输入框横向依次排列"
    );
    assert!((w_pt.1 - h_pt.1).abs() < 8.0, "W 与 H 应在同一行");
    assert!(
        auto_pt.1 > w_pt.1 + 20.0,
        "自定义选中时「自动」折到下一行，与参考布局一致"
    );

    replace_studio_input(&mut test, "自定义比例宽", "5");
    assert_eq!(test.app.custom_ratio_w, "5");
    assert_eq!(test.app.aspect_ratio, "custom");
    replace_studio_input(&mut test, "自定义比例高", "4");
    assert_eq!(test.app.custom_ratio_h, "4");
    assert_eq!(
        test.app.size, "2048x1632",
        "自定义 5:4 在 2K 粒度下计算像素尺寸"
    );
    assert_eq!(test.app.gemini_aspect_ratio_value(), "5:4");
    assert!(!test.matching_points(main, "2048 × 1632 px").is_empty());

    // 回车规范化（例如输入 05 规范为 5）。
    replace_studio_input(&mut test, "自定义比例宽", "05");
    test.key_in(main, Key::Enter);
    assert_eq!(test.app.custom_ratio_w, "5");
    assert_eq!(test.app.size, "2048x1632");

    // 自定义比例下切换粒度到 1K → 1024x816。
    click_studio_label(&mut test, "1K");
    assert_eq!(test.app.size, "1024x816");

    // 图生图共用同一比例与动态粒度设置。
    test.app.generation_mode = 1;
    test.frame();
    click_studio_label(&mut test, "16:9");
    assert_eq!(test.app.aspect_ratio, "16:9");
    assert_eq!(test.app.size, "1024x576");

    // 切换到只支持 2K/4K 的接口B：当前 1K 不在支持列表 → 自动回退为 2K，并只显示 2K/4K。
    test.app.channel = "接口B".into();
    test.frame();
    assert_eq!(test.app.resolution, "2K");
    assert_eq!(test.app.size, "2048x1152");
    ensure_studio_label_visible(&mut test, "4K");
    assert!(studio_panel_point(&test, "4K").is_some());
    assert!(studio_panel_point(&test, "1K").is_none());
    assert!(test.matching_points(main, "1K").is_empty());
    assert!(test.matching_points(main, "8K").is_empty());

    // 「自动」比例：size 为 auto、Gemini 比例字段为 auto，像素提示改为「由模型自动决定」。
    click_studio_label(&mut test, "自动");
    assert_eq!(test.app.aspect_ratio, "auto");
    assert_eq!(test.app.size, "auto");
    assert_eq!(test.app.gemini_aspect_ratio_value(), "auto");
    assert!(!test.matching_points(main, "由模型自动决定").is_empty());
}
