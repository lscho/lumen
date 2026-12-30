use super::fixtures::*;
use super::harness::*;
use crate::app::Page;
use crate::app::window_spec::canvas_ai_window_id;
use crate::app::window_spec::preview_window_id;
use crate::canvas::CANVAS_BAR_HEIGHT;
use crate::canvas::CanvasAi;
use crate::canvas::CanvasLayerMove;
use crate::canvas::CanvasScene;
use crate::canvas::canvas_toolbar_position;
use cpui::Key;
use cpui::Rect;
use cpui::Shortcut;

#[test]
fn clearing_selection_disables_node_actions_after_reload() {
    assert!(CanvasScene::default().nodes.is_empty());
    let mut scene = fixture_canvas_scene();
    scene.set_selection_ids(vec![]);
    let json = serde_json::to_vec(&scene).unwrap();
    let mut restored: CanvasScene = serde_json::from_slice(&json).unwrap();
    restored.normalize_selection();
    assert!(restored.primary().is_none());
    restored.remove_selection();
    assert_eq!(restored.nodes, scene.nodes);
}

#[test]
fn moving_a_selection_keeps_its_order_and_primary_node() {
    use CanvasLayerMove::*;
    let mut scene = fixture_canvas_scene();
    let original = scene.nodes.clone();
    scene.set_selection_ids(vec!["variant-b".into(), "reference".into()]);
    assert!(!scene.can_move(Down));
    scene.move_selection(Up);
    assert_eq!(scene.nodes[0].id, "variant-c");
    assert_eq!(scene.primary().unwrap().id, "variant-b");
    assert!(!scene.can_move(Top));
    scene.move_selection(Bottom);
    assert_eq!(scene.nodes, original);
    scene.move_selection(Top);
    scene.move_selection(Down);
    assert_eq!(scene.nodes, original);
}

#[test]
fn duplicating_nodes_does_not_link_their_fold_state_to_the_originals() {
    let mut scene = fixture_canvas_scene();
    let originals = scene.nodes.clone();
    scene.insert_copies(&originals, (24.0, 36.0));
    assert_eq!(scene.selected_ids.len(), 3);
    let copy = scene.primary().unwrap();
    assert_ne!(copy.id, originals[0].id);
    assert_eq!(copy.asset_index, originals[0].asset_index);
    assert_eq!(copy.x, originals[0].x + 24.0);
    scene.set_selection_id(&scene.selected_ids[0].clone());
    scene.toggle_batches();
    assert!(scene.nodes[3..].iter().all(|n| n.collapsed));
    assert_eq!(scene.nodes[..3], originals);
}

#[test]
fn toolbar_moves_below_near_the_top_and_hides_offscreen() {
    let view = (980.0, 680.0);
    let width = 407.0;
    let selection = Rect::new(-50.0, 30.0, 160.0, 210.0);
    let (x, y) = canvas_toolbar_position(view, selection, width).unwrap();
    assert!(x >= 0.0 && y > selection.bottom());
    let selection = Rect::new(820.0, 450.0, 300.0, 300.0);
    let (x, y) = canvas_toolbar_position(view, selection, width).unwrap();
    assert!(x + width <= view.0 && y + CANVAS_BAR_HEIGHT < selection.y);
    assert!(canvas_toolbar_position(view, Rect::new(-150.0, -150.0, 50.0, 50.0), width).is_none());
}

#[test]
fn pointer_and_keyboard_target_the_visible_selection() {
    let Some(mut test) = CanvasTest::new(980.0, 680.0) else {
        return;
    };
    test.app.page = Page::Canvas;
    test.app.canvas_scene = fixture_canvas_scene();
    test.app.canvas_zoom = 1.0;
    test.app.canvas_pan = (0.0, 0.0);
    test.frame();
    test.click((92.0, 140.0));
    assert!(test.app.canvas_scene.primary().is_none());
    test.key_in(cpui::Window::MAIN, Key::Delete);
    assert_eq!(test.app.canvas_scene.nodes.len(), 3);
    assert!(test.app.pending_delete.is_none());

    test.ctx.input.pointer = Some((740.0, 300.0));
    test.ctx.input.secondary = true;
    test.frame();
    assert_eq!(test.app.canvas_scene.primary().unwrap().id, "variant-b");
    test.key_in(cpui::Window::MAIN, Key::Escape);
    assert_eq!(test.app.canvas_scene.primary().unwrap().id, "variant-b");
    test.ctx.input.shortcuts.push(Shortcut::command('d'));
    test.frame();
    assert_eq!(test.app.canvas_scene.nodes.len(), 4);
    test.shortcut_in(cpui::Window::MAIN, Shortcut::command('z'));
    assert_eq!(test.app.canvas_scene.nodes.len(), 3);
    assert_eq!(test.app.canvas_scene.primary().unwrap().id, "variant-b");
}

#[test]
fn canvas_ai_and_image_preview_open_as_native_windows() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let ai_win = canvas_ai_window_id();
    let preview_win = preview_window_id();

    // 画布 AI 动作（变体）打开独立原生窗口而非 ui.dialog("canvas-ai")。
    test.app.canvas_ai = CanvasAi::Variation;
    test.app.show_canvas_ai = true;
    test.app.raise_windows.push(canvas_ai_window_id());
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.app.show_canvas_ai);
    assert!(test.is_open(ai_win));
    test.click_label(ai_win, "月光氛围");
    assert!(!test.app.canvas_prompt.is_empty());
    test.key_in(ai_win, Key::Escape);
    assert!(!test.app.show_canvas_ai);
    assert!(!test.is_open(ai_win));

    // 原图预览也是独立原生窗口，Esc 只关预览窗口。
    test.app.preview_item = Some((test_bitmap(), "预览原图".into()));
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(preview_win));
    test.click_in(preview_win, (1052.0, 28.0));
    assert!(
        test.app.preview_item.is_some(),
        "预览窗口右上角无自绘关闭按钮"
    );
    test.key_in(preview_win, Key::Escape);
    assert!(test.app.preview_item.is_none());
    assert!(!test.is_open(preview_win));
}
