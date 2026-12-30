use super::fixtures::*;
use super::harness::*;
use crate::app::state::Workbench;
use crate::app::window_spec::redraw_window_id;
use crate::redraw::LocalRedrawColor;
use crate::redraw::LocalRedrawMode;
use crate::redraw::LocalRedrawTool;
use crate::util::fit_image_size;
use cpui::Bitmap;
use cpui::Key;
use cpui::Rect;
use std::fs;
use uuid::Uuid;

#[test]
fn local_redraw_brush_and_eraser_update_the_transparent_mask() {
    let mut app =
        Workbench::new(std::env::temp_dir().join(format!("lumen-mask-test-{}", Uuid::new_v4())));
    app.local_redraw_size = (16, 12);
    app.local_redraw_overlay_rgba = vec![0; 16 * 12 * 4];
    app.local_redraw_mask_rgba = vec![255; 16 * 12 * 4];
    app.local_redraw_brush_size = 6.0;

    let image_rect = Rect::new(0.0, 0.0, 16.0, 12.0);
    app.apply_local_redraw_line((8.0, 6.0), (8.0, 6.0), image_rect);
    assert!(app.local_redraw_has_selection());
    assert!(
        app.local_redraw_mask_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == 0)
    );

    app.local_redraw_tool = LocalRedrawTool::Eraser;
    app.apply_local_redraw_line((8.0, 6.0), (8.0, 6.0), image_rect);
    assert!(!app.local_redraw_has_selection());
    assert!(
        app.local_redraw_mask_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );

    let png = app.local_redraw_mask_png().expect("mask PNG");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(Bitmap::from_png(&png).is_ok());
    let _ = fs::remove_dir_all(&app.store.root);
}

#[test]
fn redraw_native_window_tools_swatches_undo_redo_clear_and_slider() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    seed_selected_node_with_bitmap(&mut test);
    let win = redraw_window_id();
    test.app.begin_local_redraw(LocalRedrawMode::Local);
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.app.show_local_redraw);
    assert!(test.is_open(win));
    assert!(!test.app.local_redraw_has_selection());
    assert_eq!(test.app.local_redraw_brush_size, 90.0);

    // 未涂抹时确认按钮禁用，点击不会生成也不关闭窗口。
    assert_eq!(test.label_clickable(win, "确认并生成"), Some(false));
    test.click_label(win, "确认并生成");
    assert!(test.app.show_local_redraw);
    assert!(test.is_open(win));
    assert!(!test.app.generation_busy);

    // 窗口内容：根据 1240x800 原生窗口尺寸计算图片与右侧面板位置并真实拖拽涂抹。
    let (ww, wh) = (1240.0, 800.0);
    let controls_w = (ww * 0.28_f32).clamp(340.0, 380.0);
    let left_w = ww - controls_w - 1.0;
    let body_h = wh - 72.0 - 1.0;
    let stage_w = left_w - 40.0;
    let stage_h = body_h - 44.0 - 18.0;
    let (image_w, image_h) = fit_image_size(
        &test.app.local_redraw_bitmap.clone().unwrap(),
        stage_w - 56.0,
        stage_h - 56.0,
    );
    let cx = (left_w - image_w) * 0.5;
    let cy = 44.0 + (stage_h - image_h) * 0.5;
    let _ = (ww, wh);
    test.drag_in(
        win,
        (cx + image_w * 0.35, cy + image_h * 0.45),
        (cx + image_w * 0.6, cy + image_h * 0.55),
    );
    assert!(test.app.local_redraw_has_selection());
    assert!(!test.app.local_redraw_drawing);

    test.click_label(win, "橡皮擦");
    assert_eq!(test.app.local_redraw_tool, LocalRedrawTool::Eraser);
    test.drag_in(
        win,
        (cx + image_w * 0.35, cy + image_h * 0.45),
        (cx + image_w * 0.6, cy + image_h * 0.55),
    );
    assert!(!test.app.local_redraw_has_selection());

    test.click_label(win, "撤销");
    assert!(test.app.local_redraw_has_selection());
    test.click_label(win, "重做");
    assert!(!test.app.local_redraw_has_selection());

    test.click_label(win, "绿色标记");
    assert_eq!(test.app.local_redraw_color, LocalRedrawColor::Green);
    test.click_label(win, "画笔");
    assert_eq!(test.app.local_redraw_tool, LocalRedrawTool::Brush);
    test.click_label(win, "粉色标记");
    assert_eq!(test.app.local_redraw_color, LocalRedrawColor::Red);

    test.click_label(win, "清除");
    assert!(!test.app.local_redraw_has_selection());
    test.click_label(win, "撤销");
    assert!(test.app.local_redraw_has_selection());

    // 点击底部「取消」关闭原生重绘窗口并同步布尔状态。
    test.click_label(win, "取消");
    assert!(!test.app.show_local_redraw);
    assert!(!test.is_open(win));

    // 再次打开后通过模拟系统红灯关闭，布尔状态同步复位且主窗口保持打开。
    test.app.begin_local_redraw(LocalRedrawMode::Local);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(win));
    test.close_via_system(win);
    assert!(!test.app.show_local_redraw);
    assert!(!test.is_open(win));
    assert!(test.is_open(cpui::Window::MAIN));
}

#[test]
fn redraw_native_window_tabs_textarea_shortcut_isolation_and_close() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    seed_selected_node_with_bitmap(&mut test);
    let win = redraw_window_id();
    test.app.begin_local_redraw(LocalRedrawMode::Local);
    for _ in 0..3 {
        test.frame();
    }

    test.click_label(win, "整图重绘");
    assert_eq!(test.app.local_redraw_mode, LocalRedrawMode::Full);
    let overlay_before = test.app.local_redraw_overlay_rgba.clone();
    test.drag_in(win, (300.0, 300.0), (420.0, 340.0));
    assert_eq!(test.app.local_redraw_overlay_rgba, overlay_before);
    assert!(!test.app.local_redraw_drawing);

    test.click_label(win, "局部重绘");
    assert_eq!(test.app.local_redraw_mode, LocalRedrawMode::Local);
    test.drag_in(win, (300.0, 300.0), (420.0, 340.0));
    assert!(test.app.local_redraw_has_selection());

    // 在重绘窗口内输入文字后，撤销只作用于该窗口文本，不影响选区。
    let prompt_label_y = {
        let pts = test.matching_points(win, "修改要求");
        assert!(!pts.is_empty(), "找不到「修改要求」标签");
        pts[0].0.1
    };
    test.click_in(win, (1050.0, prompt_label_y + 48.0));
    test.type_in(win, "x");
    assert!(test.app.local_redraw_prompt.contains('x'));
    test.key_in(win, Key::Undo);
    assert!(!test.app.local_redraw_prompt.contains('x'));
    assert!(test.app.local_redraw_has_selection());

    // 点击主窗口区域不会关闭或绕过原生重绘窗口（重绘是独立窗口而非主窗口遮罩）。
    test.click((12.0, 12.0));
    assert!(test.app.show_local_redraw);
    assert!(test.is_open(win));

    // 焦点在重绘窗口工具按钮上时 Esc 只关闭重绘窗口。
    let nodes_before = test.app.canvas_scene.nodes.len();
    test.click_label(win, "画笔");
    test.key_in(win, Key::Escape);
    assert!(!test.app.show_local_redraw);
    assert!(!test.is_open(win));
    assert_eq!(test.app.canvas_scene.nodes.len(), nodes_before);
}
