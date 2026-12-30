use super::*;
use cpui::accesskit::{Action, Role};

fn fixture_canvas_scene() -> CanvasScene {
    let node =
        |id: &str, title: &str, kind: &str, x: f32, y: f32, w: f32, h: f32, asset_index: usize| {
            CanvasNode {
                id: id.into(),
                title: title.into(),
                kind: kind.into(),
                x,
                y,
                width: w,
                height: h,
                asset_index,
                group_id: Some("batch-04".into()),
                collapsed: false,
            }
        };
    CanvasScene {
        nodes: vec![
            node(
                "reference",
                "参考图",
                "reference",
                -354.0,
                -153.0,
                464.0,
                306.0,
                0,
            ),
            node(
                "variant-b",
                "变体 B",
                "result",
                144.0,
                -153.0,
                210.0,
                139.0,
                1,
            ),
            node(
                "variant-c",
                "变体 C",
                "result",
                144.0,
                15.0,
                210.0,
                139.0,
                2,
            ),
        ],
        selected: 0,
        selected_ids: vec!["reference".into()],
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
    }
}

fn test_bitmap() -> Bitmap {
    Bitmap::from_png(include_bytes!("../assets/lumen-logo.png").as_slice()).expect("test logo png")
}

fn seed_prompt_library_fixtures(app: &mut Workbench) {
    app.store.state.prompt_categories =
        vec!["场景改图".into(), "风格模板".into(), "构图模板".into()];
    app.store.state.templates = vec![
        PromptTemplate {
            id: "t-sunset".into(),
            name: "光影替换".into(),
            prompt: "把晴天改成日落暖光氛围".into(),
            category: "场景改图".into(),
        },
        PromptTemplate {
            id: "t-editorial".into(),
            name: "杂志封面氛围".into(),
            prompt: "保持主体结构，改成杂志封面质感".into(),
            category: "风格模板".into(),
        },
    ];
    app.store.persist();
}

/// 往画布放入一个已选中且带缓存位图的节点，供局部重绘等依赖选中图片的流程测试使用。
fn seed_selected_node_with_bitmap(test: &mut CanvasTest) {
    let mut scene = CanvasScene::default();
    scene.nodes.push(CanvasNode {
        id: "node-with-image".into(),
        title: "测试图片节点".into(),
        kind: "result".into(),
        x: -100.0,
        y: -100.0,
        width: 200.0,
        height: 200.0,
        asset_index: 0,
        group_id: None,
        collapsed: false,
    });
    scene.set_selection_ids(vec!["node-with-image".into()]);
    test.app.canvas_scene = scene;
    test.app.canvas_bitmaps.insert(0, Some(test_bitmap()));
}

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

/// 多窗口离屏模拟测试夹具：
/// - 每个窗口（主窗口与所有原生弹窗窗口）拥有独立的 `Context` 与 `Offscreen`；
/// - 每帧调用公开的 `ctx.set_windows(window_id, &open_ids)`（与 CPUI runner 内部一致），
///   因此运行的是真实的 `Workbench::ui` 分发、`ui.is_window_open` 与 `ui.open_window` / `ui.close_window`；
/// - `FrameOutput.open_windows` 立即应用（对应 CPUI runner 帧后 `apply(Requests.open)`）；
/// - 窗口关闭级联删除其 `.parent` 子窗口（对应 runner `remove` / `closing`），并在关闭后执行 `reconcile_windows`；
/// - 支持 `close_via_system` 模拟系统红灯 / 标题栏关闭（先询问 `App::close_requested` 再关闭）。
struct WinSlot {
    id: cpui::Window,
    ctx: cpui::Context,
    target: cpui::Offscreen,
    parent: Option<cpui::Window>,
}

struct CanvasTest {
    app: Workbench,
    ctx: cpui::Context,
    target: cpui::Offscreen,
    slots: Vec<WinSlot>,
    clock_base: std::time::Instant,
    clock_ms: u64,
    quit_requested: bool,
    main_open: bool,
    dialog_requests: Vec<(cpui::Window, cpui::Id, cpui::FileDialogKind)>,
}

impl CanvasTest {
    fn new(w: f32, h: f32) -> Option<Self> {
        let target = cpui::Offscreen::new(w, h, 1.0).ok()?;
        let dir = std::env::temp_dir().join(format!("lumen-canvas-test-{}", Uuid::new_v4()));
        let mut app = Workbench::new(dir);
        app.page = Page::Canvas;
        let mut ctx = cpui::Context::new(Workbench::theme());
        ctx.set_locale(cpui::Locale::zh_cn());
        ctx.set_windows(cpui::Window::MAIN, &[cpui::Window::MAIN]);
        let mut test = Self {
            app,
            ctx,
            target,
            slots: Vec::new(),
            clock_base: std::time::Instant::now(),
            clock_ms: 0,
            quit_requested: false,
            main_open: true,
            dialog_requests: Vec::new(),
        };
        test.frame();
        Some(test)
    }

    fn open_ids(&self) -> Vec<cpui::Window> {
        let mut ids = Vec::new();
        if self.main_open {
            ids.push(cpui::Window::MAIN);
        }
        ids.extend(self.slots.iter().map(|s| s.id));
        ids
    }

    fn is_open(&self, id: cpui::Window) -> bool {
        if id == cpui::Window::MAIN {
            self.main_open
        } else {
            self.slots.iter().any(|s| s.id == id)
        }
    }

    fn sync_contexts(&mut self) {
        let ids = self.open_ids();
        self.ctx.set_windows(cpui::Window::MAIN, &ids);
        for slot in &mut self.slots {
            slot.ctx.set_windows(slot.id, &ids);
        }
    }

    fn apply_open(&mut self, open: Vec<(cpui::Window, Options)>) -> bool {
        let mut added = false;
        for (id, options) in open {
            if id == cpui::Window::MAIN {
                continue;
            }
            if let Some(pos) = self.slots.iter().position(|s| s.id == id) {
                let slot = self.slots.remove(pos);
                self.slots.push(slot);
            } else {
                let mut ctx = cpui::Context::new(Workbench::theme());
                ctx.set_locale(cpui::Locale::zh_cn());
                let target = cpui::Offscreen::new(options.size.0, options.size.1, 1.0)
                    .expect("offscreen target for test window");
                self.slots.push(WinSlot {
                    id,
                    ctx,
                    target,
                    parent: options.parent,
                });
                added = true;
            }
        }
        added
    }

    /// 与 CPUI runner `closing()` 一致的级联顺序（子窗口在前，被关闭窗口在后）。
    fn closing_order(&self, root: cpui::Window) -> Vec<cpui::Window> {
        let mut list = vec![root];
        let mut next = 0;
        while let Some(&p) = list.get(next) {
            let children: Vec<cpui::Window> = self
                .slots
                .iter()
                .filter(|s| s.parent == Some(p))
                .map(|s| s.id)
                .collect();
            for c in children {
                if !list.contains(&c) {
                    list.push(c);
                }
            }
            next += 1;
        }
        list.reverse();
        list
    }

    fn remove_with_cascade(&mut self, root: cpui::Window) -> bool {
        let closing = self.closing_order(root);
        let before = self.slots.len();
        self.slots.retain(|s| !closing.contains(&s.id));
        self.slots.len() != before
    }

    fn run_app_update(&mut self) {
        let plan = self.app.reconcile_windows(&self.open_ids());
        self.apply_open(plan.open);
        for window in plan.close {
            self.remove_with_cascade(window);
        }
        if plan.quit {
            self.quit_requested = true;
        }
    }

    fn frame_at_ms(&mut self, ms: u64) {
        self.clock_ms = ms;
        let t = self.clock_base + std::time::Duration::from_millis(ms);
        self.ctx.input.time = Some(t);
        for slot in &mut self.slots {
            slot.ctx.input.time = Some(t);
        }

        for _ in 0..8 {
            self.sync_contexts();
            let mut changed = false;
            let mut closed_any = false;

            if self.main_open {
                let main_out = self.ctx.frame(&mut self.target, &mut self.app);
                if let Some((id, dialog)) = &main_out.file_dialog {
                    self.dialog_requests
                        .push((cpui::Window::MAIN, *id, dialog.kind));
                }
                if !main_out.open_windows.is_empty() && self.apply_open(main_out.open_windows) {
                    changed = true;
                }
                if main_out.close_window {
                    self.main_open = false;
                    self.app.close_requested(cpui::Window::MAIN);
                    changed = true;
                    closed_any = true;
                }
            }

            let ids: Vec<cpui::Window> = self.slots.iter().map(|s| s.id).collect();
            for id in ids {
                if !self.is_open(id) {
                    continue;
                }
                self.sync_contexts();
                let app = &mut self.app;
                let Some(slot) = self.slots.iter_mut().find(|s| s.id == id) else {
                    continue;
                };
                slot.ctx.input.time = Some(t);
                let out = slot.ctx.frame(&mut slot.target, app);
                if let Some((dialog_id, dialog)) = &out.file_dialog {
                    let entry = (id, *dialog_id, dialog.kind);
                    self.dialog_requests.push(entry);
                }
                if !out.open_windows.is_empty() {
                    let open = out.open_windows;
                    if self.apply_open(open) {
                        changed = true;
                    }
                }
                if out.close_window && self.remove_with_cascade(id) {
                    changed = true;
                    closed_any = true;
                }
            }

            if closed_any {
                self.run_app_update();
            }
            if !changed {
                break;
            }
        }
        self.sync_contexts();
    }

    fn frame(&mut self) {
        self.frame_at_ms(self.clock_ms + 250);
    }

    fn win_ctx(&self, id: cpui::Window) -> &cpui::Context {
        if id == cpui::Window::MAIN {
            &self.ctx
        } else {
            &self
                .slots
                .iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("window {id:?} is not open"))
                .ctx
        }
    }

    fn win_ctx_mut(&mut self, id: cpui::Window) -> &mut cpui::Context {
        if id == cpui::Window::MAIN {
            &mut self.ctx
        } else {
            &mut self
                .slots
                .iter_mut()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("window {id:?} is not open"))
                .ctx
        }
    }

    fn click(&mut self, at: CanvasPoint) {
        self.drag((at.0, at.1), (at.0, at.1));
    }

    fn drag(&mut self, from: CanvasPoint, to: CanvasPoint) {
        self.drag_in(cpui::Window::MAIN, from, to);
    }

    fn click_in(&mut self, win: cpui::Window, at: (f32, f32)) {
        self.drag_in(win, at, at);
    }

    fn drag_in(&mut self, win: cpui::Window, from: (f32, f32), to: (f32, f32)) {
        if !self.is_open(win) {
            return;
        }
        {
            let ctx = self.win_ctx_mut(win);
            ctx.input.pointer = Some(from);
            ctx.input.down = true;
            ctx.input.pressed = true;
        }
        self.frame();
        if !self.is_open(win) {
            return;
        }
        self.win_ctx_mut(win).input.pointer = Some(to);
        self.frame();
        if !self.is_open(win) {
            return;
        }
        {
            let ctx = self.win_ctx_mut(win);
            ctx.input.down = false;
            ctx.input.released = true;
        }
        self.frame();
        if self.is_open(win) {
            self.win_ctx_mut(win).input.pointer = None;
            self.frame();
        }
    }

    fn scroll_in(&mut self, win: cpui::Window, at: (f32, f32), delta: f32) {
        let ctx = self.win_ctx_mut(win);
        ctx.input.pointer = Some(at);
        ctx.input.scroll = delta;
        self.frame();
    }

    fn key_in(&mut self, win: cpui::Window, key: Key) {
        self.win_ctx_mut(win).input.push_key(key);
        self.frame();
    }

    fn shortcut_in(&mut self, win: cpui::Window, shortcut: Shortcut) {
        self.win_ctx_mut(win).input.shortcuts.push(shortcut);
        self.frame();
    }

    /// 模拟系统原生文件/文件夹选择窗口关闭：chosen 为 Some 返回所选路径，为 None 模拟系统无法打开选择器。
    fn complete_last_dialog(&mut self, win: cpui::Window, chosen: Option<PathBuf>) {
        let (id, kind) = self
            .dialog_requests
            .iter()
            .rev()
            .find(|(window, _, _)| *window == win)
            .map(|(_, id, kind)| (*id, *kind))
            .expect("window should have opened a file dialog");
        assert_eq!(kind, cpui::FileDialogKind::OpenFolder);
        let ctx = self.win_ctx_mut(win);
        match chosen {
            Some(path) => ctx.input.file_dialog = Some((id, vec![path])),
            None => ctx.input.file_dialog_unavailable = Some(id),
        }
        self.frame();
    }

    fn type_in(&mut self, win: cpui::Window, text: &str) {
        self.win_ctx_mut(win).input.text.push_str(text);
        self.frame();
    }

    fn matching_points(&self, win: cpui::Window, label: &str) -> Vec<((f32, f32), bool)> {
        struct LabelHit {
            y: f64,
            x: f64,
            point: (f32, f32),
            clickable: bool,
            is_button: bool,
        }
        let mut found: Vec<LabelHit> = Vec::new();
        for (_, node) in self.win_ctx(win).accessibility().nodes {
            let text = node.label().unwrap_or("");
            let matched = if text.is_empty() {
                node.value() == Some(label)
            } else {
                text == label
            };
            if !matched {
                continue;
            }
            if let Some(r) = node.bounds() {
                let cx = ((r.x0 + r.x1) * 0.5) as f32;
                let cy = ((r.y0 + r.y1) * 0.5) as f32;
                found.push(LabelHit {
                    y: r.y0,
                    x: r.x0,
                    point: (cx, cy),
                    clickable: node.supports_action(Action::Click),
                    is_button: node.role() == Role::Button,
                });
            }
        }
        // 优先返回按钮控件（同名文本标签可能有多个），再按视觉位置从上到下排序。
        found.sort_by(|a, b| {
            b.is_button
                .cmp(&a.is_button)
                .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });
        found.into_iter().map(|h| (h.point, h.clickable)).collect()
    }

    fn label_clickable(&self, win: cpui::Window, label: &str) -> Option<bool> {
        self.matching_points(win, label).first().map(|(_, c)| *c)
    }

    fn click_label(&mut self, win: cpui::Window, label: &str) {
        self.click_label_nth(win, label, 0);
    }

    fn click_label_nth(&mut self, win: cpui::Window, label: &str, nth: usize) {
        self.frame();
        let points = self.matching_points(win, label);
        assert!(
            points.len() > nth,
            "window {win:?} 中未找到第 {nth} 个标签为 {label:?} 的可点击控件"
        );
        self.click_in(win, points[nth].0);
    }

    /// 模拟系统原生红灯 / 标题栏关闭按钮 / ⌘W（询问 `App::close_requested`）。
    fn close_via_system(&mut self, win: cpui::Window) {
        let closing = self.closing_order(win);
        let agreed = closing.iter().all(|&w| self.app.close_requested(w));
        assert!(agreed, "close_requested returned false for {win:?}");
        let set: std::collections::HashSet<cpui::Window> = closing.into_iter().collect();
        self.slots.retain(|s| !set.contains(&s.id));
        if win == cpui::Window::MAIN {
            self.main_open = false;
        }
        self.run_app_update();
        self.frame();
    }
}

impl Drop for CanvasTest {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.app.store.root);
    }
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
    test.click_label(win, "外观");
    assert_eq!(test.app.settings_section, "外观");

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
    assert_eq!(ids.len(), 11);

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

fn category_row_y_in_picker(test: &CanvasTest, category: &str) -> f32 {
    let win = template_picker_window_id();
    let mut ys: Vec<f32> = test
        .matching_points(win, category)
        .into_iter()
        .map(|((x, y), _)| (x, y))
        .filter(|(x, _)| *x < 215.0)
        .map(|(_, y)| y)
        .collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    ys.first().copied().expect("picker 左侧分类项")
}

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

fn count_files_recursive(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                count_files_recursive(&p)
            } else {
                1
            }
        })
        .sum()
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

fn studio_panel_point(test: &CanvasTest, label: &str) -> Option<(f32, f32)> {
    test.matching_points(cpui::Window::MAIN, label)
        .into_iter()
        .map(|(pt, _)| pt)
        .find(|(x, y)| *x < 360.0 && *y > 118.0 && *y < 782.0)
}

fn ensure_studio_label_visible(test: &mut CanvasTest, label: &str) {
    for delta in [
        0.0_f32, 220.0, 220.0, 220.0, 220.0, 220.0, 220.0, -220.0, -220.0, -220.0, -220.0, -220.0,
        -220.0, -220.0,
    ] {
        if delta != 0.0 {
            test.scroll_in(cpui::Window::MAIN, (180.0, 480.0), delta);
        }
        if studio_panel_point(test, label).is_some() {
            return;
        }
    }
    panic!("工作台参数栏未找到可见控件 {label:?}");
}

fn click_studio_label(test: &mut CanvasTest, label: &str) {
    ensure_studio_label_visible(test, label);
    let pt = studio_panel_point(test, label).unwrap();
    test.click_in(cpui::Window::MAIN, pt);
}

fn replace_studio_input(test: &mut CanvasTest, label: &str, text: &str) {
    ensure_studio_label_visible(test, label);
    let pt = studio_panel_point(test, label).unwrap();
    test.click_in(cpui::Window::MAIN, pt);
    test.key_in(cpui::Window::MAIN, Key::SelectAll);
    test.type_in(cpui::Window::MAIN, text);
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

#[test]
fn settings_granularity_selection_controls_new_channel_and_live_cards() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings_win = settings_window_id();
    test.app.store.state.channels.clear();
    test.app.settings_section = "接口".into();
    test.app.settings_query.clear();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_granularities = default_interface_granularities("openai_compatible");
    test.app.show_settings = true;
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(settings_win));
    assert_eq!(test.app.interface_granularities, vec!["1K", "2K"]);

    let scroll_to_chip = |test: &mut CanvasTest, label: &str, nth: usize| {
        let mut found = None;
        for i in 0..24 {
            let points = test.matching_points(settings_win, label);
            if let Some((pt, _)) = points.get(nth) {
                if pt.1 > 110.0 && pt.1 < 650.0 {
                    found = Some(*pt);
                    break;
                }
                let dy = if pt.1 >= 650.0 { 180.0 } else { -180.0 };
                test.scroll_in(settings_win, (640.0, 420.0), dy);
            } else if i < 12 {
                test.scroll_in(settings_win, (640.0, 420.0), 180.0);
            } else {
                test.scroll_in(settings_win, (640.0, 420.0), -180.0);
            }
        }
        found.unwrap_or_else(|| panic!("设置窗口未找到可见的 {label} (nth={nth})"))
    };

    // 默认 OpenAI 勾选 1K/2K：点选 4K、再取消 1K 与 2K 中的 2K（留下 4K 单项后不可再取消最后一项）。
    let pt = scroll_to_chip(&mut test, "支持粒度 4K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["1K", "2K", "4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 2K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["1K", "4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 1K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["4K"]);

    let pt = scroll_to_chip(&mut test, "支持粒度 4K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(
        test.app.interface_granularities,
        vec!["4K"],
        "最后一项不可取消"
    );

    // 再勾选 2K → 最终勾选为 2K/4K，填入接口信息点击「添加接口」。
    let pt = scroll_to_chip(&mut test, "支持粒度 2K", 0);
    test.click_in(settings_win, pt);
    assert_eq!(test.app.interface_granularities, vec!["2K", "4K"]);

    test.app.interface_name = "仅2K4K接口".into();
    test.app.interface_model = "gemini-nano-banana-3".into();
    test.app.interface_key = "sk-test-granularity".into();
    test.app.interface_url = "https://example.test/v1".into();
    let add_pt = loop {
        let pts = test.matching_points(settings_win, "添加接口");
        if let Some((pt, clickable)) = pts.first()
            && *clickable
            && pt.1 > 100.0
            && pt.1 < 660.0
        {
            break *pt;
        }
        test.scroll_in(settings_win, (640.0, 420.0), 180.0);
    };
    test.click_in(settings_win, add_pt);
    assert_eq!(test.app.store.state.channels.len(), 1);
    assert_eq!(test.app.store.state.channels[0].name, "仅2K4K接口");
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K"]
    );
    assert_eq!(test.app.channel, "仅2K4K接口");
    assert_eq!(
        test.app.resolution, "2K",
        "新接口默认 1K 不在勾选内，自动回退为 2K"
    );

    // 工作台只显示 2K / 4K，不显示 1K / 8K。
    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "4K");
    assert!(studio_panel_point(&test, "2K").is_some());
    assert!(studio_panel_point(&test, "4K").is_some());
    assert!(test.matching_points(cpui::Window::MAIN, "1K").is_empty());
    assert!(test.matching_points(cpui::Window::MAIN, "8K").is_empty());

    // 在已有接口卡片上勾选 8K：卡片粒度行就在卡片「删除」按钮上方 120px 内，据此与新增表单中的同名按钮区分。
    let card_chip_pt = {
        let mut found = None;
        for _ in 0..30 {
            let chips = test.matching_points(settings_win, "支持粒度 8K");
            let deletes = test.matching_points(settings_win, "删除");
            'outer: for (dpt, dclick) in &deletes {
                if !*dclick || dpt.1 < 150.0 || dpt.1 > 650.0 {
                    continue;
                }
                for (cpt, cclick) in &chips {
                    if *cclick && cpt.1 < dpt.1 && dpt.1 - cpt.1 < 120.0 && cpt.1 > 105.0 {
                        found = Some(*cpt);
                        break 'outer;
                    }
                }
            }
            if found.is_some() {
                break;
            }
            test.scroll_in(settings_win, (640.0, 420.0), 180.0);
        }
        found.expect("接口卡片内的支持粒度 8K 按钮")
    };
    test.click_in(settings_win, card_chip_pt);
    assert_eq!(
        test.app.store.state.channels[0].supported_granularities(),
        vec!["2K", "4K", "8K"]
    );

    test.app.page = Page::Studio;
    test.frame();
    ensure_studio_label_visible(&mut test, "8K");
    assert!(
        studio_panel_point(&test, "8K").is_some(),
        "卡片勾选 8K 后参数面板动态显示 8K"
    );
}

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

fn multi_model_channel(id: &str, name: &str, protocol: &str, models: &[&str]) -> Channel {
    let models: Vec<String> = models.iter().map(|model| (*model).to_string()).collect();
    Channel {
        id: id.into(),
        name: name.into(),
        kind: if protocol == "gemini_native" {
            "Gemini 原生".into()
        } else {
            "OpenAI 兼容".into()
        },
        base_url: "https://example.test/v1".into(),
        model: models.first().cloned().unwrap_or_default(),
        models,
        enabled: true,
        protocol: protocol.into(),
        granularities: default_channel_granularities(),
    }
}

fn scroll_settings_to_label(test: &mut CanvasTest, label: &str) -> (f32, f32) {
    let win = settings_window_id();
    for index in 0..40 {
        let found = test
            .matching_points(win, label)
            .into_iter()
            .map(|(point, _)| point)
            .find(|(x, y)| *x > 210.0 && *y > 110.0 && *y < 650.0);
        if let Some(point) = found {
            return point;
        }
        let delta = if index < 18 { 180.0 } else { -180.0 };
        test.scroll_in(win, (640.0, 420.0), delta);
    }
    panic!("设置窗口中未找到可见标签 {label:?}");
}

#[test]
fn legacy_channel_models_migrate_and_add_form_requires_api_key() {
    let legacy: Channel = serde_json::from_value(serde_json::json!({
        "id": "legacy-1",
        "name": "旧接口",
        "kind": "OpenAI 兼容",
        "base_url": "https://example.test/v1",
        "model": "gpt-image-1",
        "enabled": true
    }))
    .unwrap();
    assert_eq!(legacy.available_models(), vec!["gpt-image-1"]);
    assert_eq!(legacy.default_model(), "gpt-image-1");

    let Some(mut test) = CanvasTest::new(1280.0, 860.0) else {
        return;
    };
    test.app.store.state.channels.clear();
    test.app.interface_name = "多模型接口".into();
    test.app.interface_url = "https://api.example.test/v1".into();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_models = vec!["gpt-image-1".into(), "gpt-image-1.5".into()];

    test.app.add_interface_from_form();
    assert!(test.app.store.state.channels.is_empty());
    assert!(
        test.app
            .settings_notice
            .as_deref()
            .unwrap_or("")
            .contains("API Key")
    );

    let secret = "sk-secret-upfront-only";
    test.app.interface_key = secret.into();
    test.app.add_interface_from_form();
    assert_eq!(test.app.store.state.channels.len(), 1);
    let added = test.app.store.state.channels[0].clone();
    assert_eq!(added.models, vec!["gpt-image-1", "gpt-image-1.5"]);
    assert_eq!(added.model, "gpt-image-1");
    assert_eq!(test.app.channel, "多模型接口");
    assert_eq!(test.app.model, "gpt-image-1");
    assert!(test.app.interface_key.is_empty());
    assert_eq!(
        CredentialStore::get(&added.id).as_deref(),
        Some(secret),
        "新增接口时应立即把密钥写入凭据存储"
    );
    let persisted = fs::read_to_string(&test.app.store.path).unwrap();
    assert!(!persisted.contains(secret), "API Key 不得写入 state.json");
    assert!(persisted.contains("gpt-image-1.5"));

    // 手动输入框里未点「添加」的模型 ID，在提交时也会一并纳入多模型列表。
    test.app.interface_name = "Gemini 多模型".into();
    test.app.interface_url = "https://generativelanguage.googleapis.com".into();
    test.app.interface_protocol = "gemini_native".into();
    test.app.interface_key = "sk-gemini-test".into();
    test.app.interface_model = "gemini-2.5-flash-image".into();
    test.app.add_interface_from_form();
    assert_eq!(test.app.store.state.channels.len(), 2);
    assert_eq!(
        test.app.store.state.channels[1].models,
        vec!["gemini-2.5-flash-image"]
    );
}

#[test]
fn openai_fetch_button_only_selects_gpt_image_models_and_manual_add_works() {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock model server");
    let address = listener.local_addr().unwrap();
    let body = serde_json::json!({
        "data": [
            { "id": "gpt-4o" },
            { "id": "gpt-image-1" },
            { "id": "gpt-5" },
            { "id": "gpt-image-1-mini" },
            { "id": "gpt-image-1" },
            { "id": "text-embedding-3-small" }
        ]
    })
    .to_string();
    let (request_tx, request_rx) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept model request");
        stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    bytes.extend_from_slice(&buffer[..read]);
                    if bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        let _ = request_tx.send(String::from_utf8_lossy(&bytes).to_string());
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).ok();
    });

    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    test.app.store.state.channels.clear();
    test.app.settings_section = "接口".into();
    test.app.settings_query.clear();
    test.app.interface_protocol = "openai_compatible".into();
    test.app.interface_url = format!("http://{address}/v1");
    test.app.interface_key = "sk-ui-fetch-secret".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    let fetch_point = scroll_settings_to_label(&mut test, "获取模型");
    assert!(
        !test
            .matching_points(settings_window_id(), "仅保留 gpt-image")
            .is_empty()
    );
    test.click_in(settings_window_id(), fetch_point);
    for _ in 0..100 {
        test.frame();
        if !test.app.model_fetch_busy && !test.app.interface_models.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!test.app.model_fetch_busy);
    assert_eq!(
        test.app.interface_models,
        vec!["gpt-image-1", "gpt-image-1-mini"],
        "获取模型结果必须过滤文本模型并去重"
    );

    let request = request_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("mock server received request");
    server.join().unwrap();
    assert!(request.starts_with("GET /v1/models "), "request={request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-ui-fetch-secret")
    );

    // 协议切换后清空旧协议的模型选项，Gemini 只能手动维护模型。
    let protocol_point = scroll_settings_to_label(&mut test, "新增接口协议选择");
    test.click_in(settings_window_id(), protocol_point);
    test.click_label(settings_window_id(), "Gemini 原生");
    test.frame();
    assert_eq!(test.app.interface_protocol, "gemini_native");
    assert!(test.app.interface_models.is_empty());
    let input_point = scroll_settings_to_label(&mut test, "新增接口模型输入");
    assert!(
        !test
            .matching_points(settings_window_id(), "获取模型")
            .iter()
            .any(|(point, clickable)| *clickable && point.1 > 110.0 && point.1 < 650.0),
        "Gemini 协议下不应显示获取模型按钮"
    );
    test.click_in(settings_window_id(), input_point);
    test.type_in(settings_window_id(), "gemini-2.5-flash-image");
    let add_point = scroll_settings_to_label(&mut test, "新增接口添加模型");
    test.click_in(settings_window_id(), add_point);
    assert_eq!(test.app.interface_models, vec!["gemini-2.5-flash-image"]);
    assert!(test.app.interface_model.is_empty());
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
fn removing_saved_channel_model_requires_confirmation_and_keeps_one_model() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let mut channel = multi_model_channel(
        "remove-model-channel",
        "模型确认接口",
        "openai_compatible",
        &["gpt-image-1", "gpt-image-1.5"],
    );
    channel.model = "gpt-image-1.5".into();
    let channel_id = channel.id.clone();
    test.app.store.state.channels = vec![channel];
    test.app.channel = "模型确认接口".into();
    test.app.model = "gpt-image-1.5".into();
    test.app.settings_section = "接口".into();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    test.app.request_delete(DeleteTarget::ChannelModel {
        channel_id: channel_id.clone(),
        model: "gpt-image-1.5".into(),
    });
    assert_eq!(test.app.store.state.channels[0].models.len(), 2);
    assert_eq!(test.app.confirm_parent, settings_window_id());
    for _ in 0..3 {
        test.frame();
    }
    let confirm_win = confirm_dialog_window_id();
    assert!(test.is_open(confirm_win));
    assert_eq!(
        test.app.window_options(confirm_win).parent,
        Some(settings_window_id())
    );
    assert_eq!(test.app.store.state.channels[0].models.len(), 2);

    test.key_in(confirm_win, Key::Enter);
    assert!(!test.is_open(confirm_win));
    assert_eq!(test.app.store.state.channels[0].models, vec!["gpt-image-1"]);
    assert_eq!(test.app.store.state.channels[0].model, "gpt-image-1");
    assert_eq!(test.app.model, "gpt-image-1");

    // 最后一个模型受保护，即使直接调用删除逻辑也不会清空。
    test.app.delete_channel_model(&channel_id, "gpt-image-1");
    assert_eq!(test.app.store.state.channels[0].models, vec!["gpt-image-1"]);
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

#[test]
fn storage_download_dir_parsing_and_path_expansion() {
    let home = Path::new("/home/tester");
    assert_eq!(
        parse_xdg_download_dir(
            "XDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/下载\"\n",
            home
        ),
        Some(PathBuf::from("/home/tester/下载"))
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=${HOME}/Custom", home),
        Some(PathBuf::from("/home/tester/Custom"))
    );
    assert_eq!(
        parse_xdg_download_dir(
            "  XDG_DOWNLOAD_DIR = ignored\nXDG_DOWNLOAD_DIR=\"/mnt/data/Downloads/\"\n",
            home
        ),
        Some(PathBuf::from("/mnt/data/Downloads"))
    );
    // XDG 规范中指向 $HOME 表示禁用该用户目录，相对路径也不合法，均应回退默认 Downloads。
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"$HOME/\"", home),
        None
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"Downloads\"", home),
        None
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"$HOMEBREW/dl\"", home),
        None
    );
    assert_eq!(
        expand_home_vars("$HOMEBREW/dl", home),
        PathBuf::from("$HOMEBREW/dl")
    );

    assert_eq!(
        expand_user_path("  \"~/Pictures/Lumen\"  "),
        user_home_dir().join("Pictures/Lumen")
    );
    assert_eq!(expand_user_path("~"), user_home_dir());
    assert!(expand_user_path("   ").as_os_str().is_empty());
    assert_eq!(resolve_storage_dir(""), default_download_dir());

    #[cfg(not(target_os = "windows"))]
    {
        let missing_home = Path::new("/tmp/lumen-nonexistent-home-for-xdg-test");
        assert_eq!(
            default_download_dir_with_home(missing_home),
            missing_home.join("Downloads")
        );
    }
}

#[test]
fn legacy_state_without_storage_dirs_defaults_to_downloads() {
    let mut value = serde_json::to_value(AppState::default()).unwrap();
    value.as_object_mut().unwrap().remove("text_to_image_dir");
    value.as_object_mut().unwrap().remove("image_to_image_dir");
    let restored: AppState = serde_json::from_value(value).unwrap();
    assert!(restored.text_to_image_dir.is_empty());
    assert!(restored.image_to_image_dir.is_empty());
}

#[test]
fn storage_prepare_and_apply_validates_and_persists_dirs() {
    let root = std::env::temp_dir().join(format!("lumen-storage-apply-{}", Uuid::new_v4()));
    let mut app = Workbench::new(root.clone());

    assert_eq!(app.text_to_image_storage_dir(), default_download_dir());
    assert_eq!(app.image_to_image_storage_dir(), default_download_dir());

    let t2i_dir = root.join("custom-t2i");
    app.apply_storage_dir_input(false, &t2i_dir.to_string_lossy());
    assert!(t2i_dir.is_dir());
    assert_eq!(app.store.state.text_to_image_dir, t2i_dir.to_string_lossy());
    assert_eq!(app.text_to_image_dir_input, t2i_dir.to_string_lossy());

    let i2i_dir = root.join("custom-i2i");
    app.apply_storage_dir_input(true, &format!("\"{}\"", i2i_dir.display()));
    assert!(i2i_dir.is_dir());
    assert_eq!(
        app.store.state.image_to_image_dir,
        i2i_dir.to_string_lossy()
    );

    // 持久化到 state.json 后重新加载依然保留自定义目录。
    let reloaded = Store::load(root.clone());
    assert_eq!(
        resolve_storage_dir(&reloaded.state.text_to_image_dir),
        t2i_dir
    );
    assert_eq!(
        resolve_storage_dir(&reloaded.state.image_to_image_dir),
        i2i_dir
    );

    // 父路径是普通文件时无法创建目录：设置失败且不破坏原配置。
    let blocker = root.join("blocker-file");
    fs::write(&blocker, b"file").unwrap();
    app.apply_storage_dir_input(false, &blocker.join("sub").to_string_lossy());
    assert_eq!(app.store.state.text_to_image_dir, t2i_dir.to_string_lossy());
    assert!(
        app.settings_notice
            .as_deref()
            .unwrap_or_default()
            .contains("失败")
    );

    // 清空输入保存即恢复文生图默认，且不影响图生图自定义目录。
    app.apply_storage_dir_input(false, "");
    assert!(app.store.state.text_to_image_dir.is_empty());
    assert_eq!(
        app.text_to_image_dir_input,
        default_download_dir().to_string_lossy()
    );
    assert_eq!(app.image_to_image_storage_dir(), i2i_dir);

    let _ = fs::remove_dir_all(&root);
}

fn storage_test_png_bytes() -> Vec<u8> {
    let bitmap = Bitmap::from_rgba(8, 6, vec![180; 8 * 6 * 4]).expect("test bitmap");
    cpui::ClipboardImage::from_bitmap(&bitmap)
        .map(|image| image.into_png())
        .expect("encode png")
}

#[test]
fn storage_apply_generation_writes_to_configured_dirs_and_falls_back() {
    let root = std::env::temp_dir().join(format!("lumen-storage-gen-{}", Uuid::new_v4()));
    let mut app = Workbench::new(root.clone());
    let t2i_dir = root.join("out-t2i");
    let i2i_dir = root.join("out-i2i");
    app.apply_storage_dir_input(false, &t2i_dir.to_string_lossy());
    app.apply_storage_dir_input(true, &i2i_dir.to_string_lossy());

    let png = storage_test_png_bytes();
    // 文生图结果落到文生图目录；即使结果返回时界面切到了图生图模式，outcome 记录的 save_dir 依然生效。
    app.generation_mode = 1;
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png.clone(),
            mime_type: "image/png".into(),
        }]),
        prompt: "一只猫".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: t2i_dir.clone(),
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&t2i_dir));
    assert!(app.studio_paths[0].is_file());
    assert_eq!(fs::read_dir(&i2i_dir).map(|it| it.count()).unwrap_or(0), 0);

    // 图生图结果落到图生图目录。
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png.clone(),
            mime_type: "image/png".into(),
        }]),
        prompt: "换成夜景".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: i2i_dir.clone(),
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&i2i_dir));
    assert!(app.studio_paths[0].is_file());

    // 历史记录仍通过 SQLite 找到绝对路径，资料库 load_assets 也通过 asset_order 找回外部目录图片。
    assert_eq!(app.db.load_history("", "全部").len(), 2);
    let reloaded_store = Store::load(root.clone());
    let reloaded_assets = reloaded_store.load_assets();
    assert!(
        app.local_assets
            .iter()
            .filter(|p| p.starts_with(&t2i_dir) || p.starts_with(&i2i_dir))
            .all(|p| reloaded_assets.contains(p))
    );

    // 自定义目录失效（被普通文件阻挡）时自动回退到原资料库 assets 目录，不丢已生成的图。
    let blocker = root.join("dir-blocker");
    fs::write(&blocker, b"file").unwrap();
    let bad_dir = blocker.join("cannot-create");
    let fallback_expected = app.current_assets_dir();
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png,
            mime_type: "image/png".into(),
        }]),
        prompt: "回退测试".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: bad_dir,
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&fallback_expected));
    assert!(app.studio_paths[0].is_file());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn storage_settings_page_renders_and_supports_input_dialog_and_reset() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let win = settings_window_id();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(win));

    test.click_label(win, "存储");
    assert_eq!(test.app.settings_section, "存储");
    for label in ["文生图保存位置", "图生图保存位置"] {
        assert!(
            !test.matching_points(win, label).is_empty(),
            "存储设置页应展示 {label}"
        );
    }
    assert!(
        test.matching_points(win, "系统下载目录").is_empty(),
        "不应展示系统下载目录信息行"
    );

    // 搜索「存储」直接定位到「存储」设置页。
    test.app.settings_section = "接口".into();
    test.app.settings_query = "存储".into();
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.settings_section, "存储");
    test.app.settings_query.clear();
    test.frame();

    // 文生图：聚焦输入框 -> 全选 -> 输入新目录 -> 回车生效。
    let t2i_target = test.app.store.root.join("ui-t2i");
    test.click_label(win, "文生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.type_in(win, &t2i_target.to_string_lossy());
    test.key_in(win, Key::Enter);
    assert_eq!(
        test.app.store.state.text_to_image_dir,
        t2i_target.to_string_lossy()
    );
    assert!(t2i_target.is_dir());

    // 图生图：输入后未回车前不立即写入配置，点击出现的「保存」按钮后生效。
    let i2i_target = test.app.store.root.join("ui-i2i");
    test.click_label(win, "图生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.type_in(win, &i2i_target.to_string_lossy());
    assert!(
        test.app.store.state.image_to_image_dir.is_empty(),
        "仅输入未提交时不应写入存储配置"
    );
    assert!(!test.matching_points(win, "保存图生图存储位置").is_empty());
    test.click_label(win, "保存图生图存储位置");
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        i2i_target.to_string_lossy()
    );

    // 原生文件夹选择器：选择图生图目录返回真实目录路径后立即应用。
    let picked = test.app.store.root.join("picked-i2i");
    fs::create_dir_all(&picked).unwrap();
    test.click_label(win, "选择图生图存储位置");
    test.complete_last_dialog(win, Some(picked.clone()));
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );

    // 系统无法打开文件夹选择器时给出错误提示且不破坏原配置。
    test.click_label(win, "选择图生图存储位置");
    test.complete_last_dialog(win, None);
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );
    assert!(
        test.app
            .settings_notice
            .as_deref()
            .unwrap_or_default()
            .contains("失败")
    );

    // 不显示重置按钮；清空输入后回车即恢复默认下载目录。
    assert!(
        test.matching_points(win, "恢复文生图存储位置默认")
            .is_empty()
    );
    test.click_label(win, "文生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.key_in(win, Key::Backspace);
    test.key_in(win, Key::Enter);
    assert!(test.app.store.state.text_to_image_dir.is_empty());
    assert_eq!(
        test.app.text_to_image_dir_input,
        default_download_dir().to_string_lossy()
    );

    // 无效输入报错且不覆盖已保存的图生图目录。
    let blocker = test.app.store.root.join("ui-blocker");
    fs::write(&blocker, b"file").unwrap();
    test.app
        .apply_storage_dir_input(true, &blocker.join("nested").to_string_lossy());
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn update_dialog_view_matches_winc_copy_and_button_mapping() {
    let current = updates::CURRENT_VERSION;
    let found = updates::UpdateState::Found {
        version: "0.9.9".into(),
        notes: String::new(),
    };
    let install_view = update_dialog_view(&found, true, current);
    assert_eq!(install_view.title, "新版本的 Lumen 已经发布");
    assert_eq!(
        install_view.message,
        format!("Lumen 0.9.9 可供下载，您现在的版本是 {current}。要现在下载吗？")
    );
    assert_eq!(install_view.primary_label, "安装更新");
    assert_eq!(install_view.primary_action, DialogPrimary::Install);
    assert_eq!(install_view.secondary_label, Some("稍后"));
    assert!(install_view.show_skip);

    let page_view = update_dialog_view(&found, false, current);
    assert_eq!(page_view.primary_label, "前往下载");
    assert_eq!(page_view.primary_action, DialogPrimary::OpenPage);
    assert!(page_view.show_skip);

    let latest = update_dialog_view(&updates::UpdateState::Latest, true, current);
    assert_eq!(latest.primary_label, "好");
    assert_eq!(latest.secondary_label, None);
    assert_eq!(latest.primary_action, DialogPrimary::Dismiss);

    let checking = update_dialog_view(&updates::UpdateState::Checking, true, current);
    assert!(checking.show_spinner);
    assert_eq!(checking.primary_action, DialogPrimary::Dismiss);

    let downloading = update_dialog_view(
        &updates::UpdateState::Downloading {
            version: "0.9.9".into(),
            percent: 42,
        },
        true,
        current,
    );
    assert_eq!(downloading.percent, Some(42));
    assert_eq!(downloading.primary_label, "后台下载");

    let ready = update_dialog_view(
        &updates::UpdateState::Ready {
            version: "0.9.9".into(),
        },
        true,
        current,
    );
    assert_eq!(ready.primary_label, "重启并安装");
    assert_eq!(ready.primary_action, DialogPrimary::Restart);

    let failed = update_dialog_view(
        &updates::UpdateState::Failed("网络错误".into()),
        true,
        current,
    );
    assert_eq!(failed.title, "检查更新失败");
    assert_eq!(failed.message, "网络错误");
    assert_eq!(failed.primary_label, "重试");
    assert_eq!(failed.primary_action, DialogPrimary::Check);

    let install_failed = update_dialog_view(
        &updates::UpdateState::InstallFailed("磁盘不足".into()),
        true,
        current,
    );
    assert_eq!(install_failed.primary_label, "重试安装");
    assert_eq!(install_failed.primary_action, DialogPrimary::Install);

    // 顶栏提醒与跳过版本过滤
    assert_eq!(
        topbar_update_hint(&found, ""),
        Some("新版本 0.9.9".to_string())
    );
    assert_eq!(topbar_update_hint(&found, "0.9.9"), None);
    assert_eq!(
        topbar_update_hint(
            &updates::UpdateState::Ready {
                version: "0.9.9".into()
            },
            "0.9.9"
        ),
        Some("0.9.9 待重启".to_string())
    );
}

#[test]
fn topbar_update_pill_pops_native_update_dialog_and_skip_hides_pill() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let update_win = update_dialog_window_id();
    test.app.page = Page::Studio;
    test.app.update_state_override = Some(updates::UpdateState::Found {
        version: "0.9.9".into(),
        notes: String::new(),
    });
    for _ in 0..3 {
        test.frame();
    }

    assert!(!test.matching_points(main, "新版本 0.9.9").is_empty());
    test.click_label(main, "新版本 0.9.9");
    for _ in 0..3 {
        test.frame();
    }

    assert!(
        test.is_open(update_win),
        "点击顶栏新版本胶囊应弹出软件更新原生窗口"
    );
    assert!(!test.app.show_settings, "不应再跳转打开设置窗口");
    assert!(!test.is_open(settings_window_id()));
    assert_eq!(test.app.dialog_parent(update_win), Some(main));

    assert!(
        !test
            .matching_points(update_win, "新版本的 Lumen 已经发布")
            .is_empty()
    );
    let expected_msg = if updates::can_install() {
        format!(
            "Lumen 0.9.9 可供下载，您现在的版本是 {}。要现在下载吗？",
            updates::CURRENT_VERSION
        )
    } else {
        format!(
            "Lumen 0.9.9 可供下载，您现在的版本是 {}。当前安装方式需前往发布页下载新版本。",
            updates::CURRENT_VERSION
        )
    };
    assert!(!test.matching_points(update_win, &expected_msg).is_empty());
    assert!(!test.matching_points(update_win, "跳过这个版本").is_empty());
    assert!(!test.matching_points(update_win, "稍后").is_empty());
    assert!(test.matching_points(update_win, "关闭").is_empty());
    let primary_label = if updates::can_install() {
        "安装更新"
    } else {
        "前往下载"
    };
    assert!(!test.matching_points(update_win, primary_label).is_empty());

    // 点击「跳过这个版本」：关闭弹窗、写入 state.json，且顶栏不再显示该版本提醒。
    test.click_label(update_win, "跳过这个版本");
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.app.show_update_dialog);
    assert!(!test.is_open(update_win));
    assert_eq!(test.app.store.state.skipped_update_version, "0.9.9");
    assert!(test.matching_points(main, "新版本 0.9.9").is_empty());

    let reloaded = Store::load(test.app.store.root.clone());
    assert_eq!(reloaded.state.skipped_update_version, "0.9.9");

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn settings_update_dialog_is_parented_to_settings_and_cascades() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings = settings_window_id();
    let update_win = update_dialog_window_id();
    test.app.update_state_override = Some(updates::UpdateState::Checking);
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    // 模拟设置窗口手动检查更新弹出的更新窗口（从设置窗口上下文弹出）。
    test.app.open_update_dialog(true);
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(update_win));
    assert_eq!(test.app.dialog_parent(update_win), Some(settings));
    assert_eq!(
        test.app.window_options(update_win).parent,
        Some(settings),
        "从设置弹出的更新窗口应设置 .parent 为设置窗口"
    );
    assert!(
        !test.matching_points(update_win, "正在检查更新…").is_empty(),
        "手动检查时应弹出窗口展示正在检查更新状态"
    );

    // Esc 只关闭更新弹窗，不影响设置窗口。
    test.key_in(update_win, Key::Escape);
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.app.show_update_dialog);
    assert!(!test.is_open(update_win));
    assert!(test.app.show_settings);
    assert!(test.is_open(settings));

    // 再次打开后关闭设置窗口，子弹窗必须级联关闭且不会被重新打开。
    test.app.open_update_dialog(true);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(update_win));
    test.close_via_system(settings);
    for _ in 0..4 {
        test.frame();
    }
    assert!(!test.is_open(settings));
    assert!(!test.is_open(update_win));
    assert!(!test.app.show_update_dialog);

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}
