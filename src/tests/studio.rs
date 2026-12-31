use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::config::Channel;
use crate::studio::ratio::size_display_text;
use crate::studio::widgets::studio_flow_image_size;
use cpui::Bitmap;
use cpui::Key;
use std::path::PathBuf;

#[test]
fn studio_ratio_header_shows_hint_and_more_settings_aligns_with_sections() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    test.app.store.state.channels = vec![Channel {
        id: "ch-a".into(),
        name: "接口A".into(),
        kind: "Gemini 原生".into(),
        base_url: "https://example.test".into(),
        model: "gemini-nano-banana-3".into(),
        models: Vec::new(),
        enabled: true,
        protocol: "gemini_native".into(),
        granularities: vec!["1K".into(), "2K".into(), "4K".into()],
        max_concurrency: 3,
    }];
    test.app.channel = "接口A".into();
    test.app.page = Page::Studio;
    test.app.set_aspect_ratio("1:1");
    test.app.more_settings_open = false;
    test.frame();

    // 画面比例右侧只有提示文字，不再有「按比例 / 自定义 / 自动」下拉框。
    assert!(test.matching_points(main, "按比例").is_empty());
    ensure_studio_label_visible(&mut test, "当前比例 1:1");

    let bounds_of = |test: &CanvasTest, label: &str| {
        let mut found = None;
        for (_, node) in test.win_ctx(main).accessibility().nodes {
            let text = node.label().unwrap_or("");
            let matched = if text.is_empty() {
                node.value() == Some(label)
            } else {
                text == label
            };
            if matched && let Some(r) = node.bounds() {
                found = Some((r.x0, r.y0, r.x1, r.y1));
                break;
            }
        }
        found
    };

    // 滚动到底部附近，使「更多设置」「数量」「分辨率」都处于可见区域。
    let mut more_bounds = bounds_of(&test, "更多设置").expect("更多设置可访问性节点");
    for _ in 0..12 {
        let cy = (more_bounds.1 + more_bounds.3) * 0.5;
        if cy > 140.0 && cy < 800.0 && bounds_of(&test, "数量").is_some() {
            break;
        }
        test.scroll_in(
            main,
            (180.0, 480.0),
            if cy >= 800.0 { 150.0 } else { -150.0 },
        );
        more_bounds = bounds_of(&test, "更多设置").expect("更多设置可访问性节点");
    }
    let qty_bounds = bounds_of(&test, "数量").expect("数量标签节点");
    let res_bounds = bounds_of(&test, "分辨率").expect("分辨率标签节点");
    assert!(
        (more_bounds.0 - qty_bounds.0).abs() < 1.0 && (more_bounds.0 - res_bounds.0).abs() < 1.0,
        "更多设置左边缘应与数量、分辨率标签对齐：more={more_bounds:?} qty={qty_bounds:?} res={res_bounds:?}"
    );

    // 折叠头高度紧凑，点击可正常展开/收起。
    assert!(more_bounds.3 - more_bounds.1 < 30.0);
    let more_center = (
        ((more_bounds.0 + more_bounds.2) * 0.5) as f32,
        ((more_bounds.1 + more_bounds.3) * 0.5) as f32,
    );
    test.click_in(main, more_center);
    assert!(test.app.more_settings_open);
    // 展开后位置可能下移，重新取坐标再点一次收起。
    ensure_studio_label_visible(&mut test, "更多设置");
    click_studio_label(&mut test, "更多设置");
    assert!(!test.app.more_settings_open);

    // 切换比例与自定义比例后，提示文字同步更新。
    click_studio_label(&mut test, "16:9");
    ensure_studio_label_visible(&mut test, "当前比例 16:9");
    click_studio_label(&mut test, "自定义");
    test.app.custom_ratio_w = "5".into();
    test.app.custom_ratio_h = "4".into();
    test.app.commit_custom_ratio_input();
    test.frame();
    ensure_studio_label_visible(&mut test, "自定义比例 5:4");
}

#[test]
fn studio_model_dropdown_switches_models_and_normalizes_on_channel_change() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let channel_a = multi_model_channel(
        "multi-a",
        "接口A",
        "openai_compatible",
        &["gpt-image-1", "gpt-image-1.5"],
    );
    let channel_b = multi_model_channel(
        "multi-b",
        "接口B",
        "gemini_native",
        &["gemini-2.5-flash-image", "gemini-3-image"],
    );
    test.app.store.state.channels = vec![channel_a, channel_b];
    test.app.channel = "接口A".into();
    test.app.model = "gpt-image-1".into();
    test.app.page = Page::Studio;
    test.frame();

    ensure_studio_label_visible(&mut test, "选择生图模型");
    click_studio_label(&mut test, "选择生图模型");
    assert!(!test.matching_points(main, "gpt-image-1.5").is_empty());
    assert!(test.matching_points(main, "gemini-3-image").is_empty());
    test.click_label(main, "gpt-image-1.5");
    test.frame();
    assert_eq!(test.app.model, "gpt-image-1.5");
    assert_eq!(test.app.store.state.channels[0].model, "gpt-image-1.5");

    ensure_studio_label_visible(&mut test, "选择生图接口");
    click_studio_label(&mut test, "选择生图接口");
    test.click_label(main, "接口B");
    test.frame();
    assert_eq!(test.app.channel, "接口B");
    assert_eq!(test.app.model, "gemini-2.5-flash-image");

    ensure_studio_label_visible(&mut test, "选择生图模型");
    click_studio_label(&mut test, "选择生图模型");
    assert!(!test.matching_points(main, "gemini-3-image").is_empty());
    assert!(test.matching_points(main, "gpt-image-1.5").is_empty());
    test.key_in(main, Key::Escape);

    // 局部重绘可以选择任一接口下配置的模型，并定位到包含该模型的接口。
    test.app.local_redraw_model = "gpt-image-1.5".into();
    let target = test.app.local_redraw_target_channel().unwrap();
    assert_eq!(target.id, "multi-a");
    let redraw_models: Vec<String> = test
        .app
        .local_redraw_model_choices()
        .into_iter()
        .map(|(value, _)| value)
        .collect();
    assert!(redraw_models.contains(&"gpt-image-1.5".to_string()));
    assert!(redraw_models.contains(&"gemini-3-image".to_string()));
}

#[test]
fn studio_flow_image_size_preserves_bitmap_aspect_ratio() {
    let make_bitmap = |w: u32, h: u32| {
        Bitmap::from_rgba(w, h, vec![200u8; (w * h * 4) as usize]).expect("bitmap")
    };
    for (bw, bh) in [(160u32, 90u32), (90, 160), (100, 100), (240, 80), (90, 210)] {
        let bitmap = make_bitmap(bw, bh);
        let (w, h) = studio_flow_image_size(&bitmap, 250.0, 920.0);
        assert!(w > 0.0 && h > 0.0);
        assert!(w <= 920.01, "width {w} must not exceed max_w");
        let expected_ratio = bw as f32 / bh as f32;
        assert!(
            ((w / h) - expected_ratio).abs() < 0.002,
            "aspect ratio mismatch for {bw}x{bh}: {w}x{h}"
        );
    }
}

#[test]
fn studio_flow_results_wrap_by_aspect_and_hide_circled_notices() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let make_bitmap = |w: u32, h: u32, value: u8| {
        Bitmap::from_rgba(w, h, vec![value; (w * h * 4) as usize]).expect("bitmap")
    };
    let bitmaps = vec![
        make_bitmap(160, 90, 160),
        make_bitmap(100, 100, 120),
        make_bitmap(90, 160, 90),
    ];
    test.app.studio_paths = (0..bitmaps.len())
        .map(|i| PathBuf::from(format!("/tmp/lumen-flow-test-{i}.png")))
        .collect();
    test.app.studio_bitmaps = bitmaps;
    test.app.selected = 0;
    test.app.page = Page::Studio;
    test.app.studio_compare = false;
    test.app.generation_status = Some("已通过测试接口生成并保存 3 张".into());
    test.app.generated_notice = Some("结果已保存到本地资料库".into());
    for _ in 0..4 {
        test.frame();
    }

    assert!(
        test.matching_points(main, "结果已保存到本地资料库")
            .is_empty(),
        "底部「结果已保存到本地资料库」提示应移除"
    );
    assert_eq!(
        test.matching_points(main, "已通过测试接口生成并保存 3 张")
            .len(),
        1,
        "左下角重复的生成状态提示应移除，仅保留结果区顶部状态"
    );
    let selected_line = format!(
        "已选 A · {} · {}",
        test.app.model,
        size_display_text(&test.app.size)
    );
    assert!(!test.matching_points(main, &selected_line).is_empty());
    assert!(!test.matching_points(main, "前往设置添加接口").is_empty());

    let bounds_of_image = |label: &str| {
        test.win_ctx(main)
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .and_then(|(_, node)| node.bounds())
            .unwrap_or_else(|| panic!("未找到图片节点 {label}"))
    };
    let a = bounds_of_image("生成结果变体 A");
    let b = bounds_of_image("生成结果变体 B");
    let c = bounds_of_image("生成结果变体 C");
    let size_of = |r: cpui::accesskit::Rect| ((r.x1 - r.x0) as f32, (r.y1 - r.y0) as f32);
    let (aw, ah) = size_of(a);
    let (bw, bh) = size_of(b);
    let (cw, ch) = size_of(c);
    assert!(
        ((aw / ah) - (160.0 / 90.0)).abs() < 0.02,
        "A ratio {aw}x{ah}"
    );
    assert!(((bw / bh) - 1.0).abs() < 0.02, "B ratio {bw}x{bh}");
    assert!(
        ((cw / ch) - (90.0 / 160.0)).abs() < 0.02,
        "C ratio {cw}x{ch}"
    );
    assert!(cw < aw, "竖图卡片宽度应小于横图，不被固定网格拉伸");
    assert!(
        (a.y0 - b.y0).abs() < 4.0 && (a.y0 - c.y0).abs() < 4.0,
        "三种宽度不同的图片应按流式布局排在同一行：a={a:?} b={b:?} c={c:?}"
    );
}
