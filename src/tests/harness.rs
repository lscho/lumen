use crate::app::Page;
use crate::app::state::Workbench;
use crate::canvas::CanvasPoint;
use cpui::App;
use cpui::Key;
use cpui::Options;
use cpui::Shortcut;
use cpui::accesskit::{Action, Role};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

/// 多窗口离屏模拟测试夹具：
/// - 每个窗口（主窗口与所有原生弹窗窗口）拥有独立的 `Context` 与 `Offscreen`；
/// - 每帧调用公开的 `ctx.set_windows(window_id, &open_ids)`（与 CPUI runner 内部一致），
///   因此运行的是真实的 `Workbench::ui` 分发、`ui.is_window_open` 与 `ui.open_window` / `ui.close_window`；
/// - `FrameOutput.open_windows` 立即应用（对应 CPUI runner 帧后 `apply(Requests.open)`）；
/// - 窗口关闭级联删除其 `.parent` 子窗口（对应 runner `remove` / `closing`），并在关闭后执行 `reconcile_windows`；
/// - 支持 `close_via_system` 模拟系统红灯 / 标题栏关闭（先询问 `App::close_requested` 再关闭）。
pub(super) struct WinSlot {
    pub(super) id: cpui::Window,
    pub(super) ctx: cpui::Context,
    pub(super) target: cpui::Offscreen,
    pub(super) parent: Option<cpui::Window>,
}

pub(super) struct CanvasTest {
    pub(super) app: Workbench,
    pub(super) ctx: cpui::Context,
    pub(super) target: cpui::Offscreen,
    pub(super) slots: Vec<WinSlot>,
    pub(super) clock_base: std::time::Instant,
    pub(super) clock_ms: u64,
    pub(super) quit_requested: bool,
    pub(super) main_open: bool,
    pub(super) dialog_requests: Vec<(cpui::Window, cpui::Id, cpui::FileDialogKind)>,
}

impl CanvasTest {
    pub(super) fn new(w: f32, h: f32) -> Option<Self> {
        let target = cpui::Offscreen::new(w, h, 1.0).ok()?;
        let dir = std::env::temp_dir().join(format!("lumen-canvas-test-{}", Uuid::new_v4()));
        let mut app = Workbench::new(dir);
        // 智能分层任务保存目录指向临时目录，避免测试写入用户真实下载目录。
        let layer_split_dir = app.store.root.join("layer-split-tasks");
        app.store.state.layer_split_dir = layer_split_dir.to_string_lossy().into_owned();
        app.layer_split_dir_input = layer_split_dir.to_string_lossy().into_owned();
        app.page = Page::Canvas;
        let mut ctx = cpui::Context::new(Workbench::theme());
        ctx.set_themes(Workbench::light_theme(), Workbench::theme());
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

    pub(super) fn open_ids(&self) -> Vec<cpui::Window> {
        let mut ids = Vec::new();
        if self.main_open {
            ids.push(cpui::Window::MAIN);
        }
        ids.extend(self.slots.iter().map(|s| s.id));
        ids
    }

    pub(super) fn is_open(&self, id: cpui::Window) -> bool {
        if id == cpui::Window::MAIN {
            self.main_open
        } else {
            self.slots.iter().any(|s| s.id == id)
        }
    }

    pub(super) fn sync_contexts(&mut self) {
        let ids = self.open_ids();
        self.ctx.set_windows(cpui::Window::MAIN, &ids);
        for slot in &mut self.slots {
            slot.ctx.set_windows(slot.id, &ids);
        }
    }

    pub(super) fn apply_open(&mut self, open: Vec<(cpui::Window, Options)>) -> bool {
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
                ctx.set_themes(Workbench::light_theme(), Workbench::theme());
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
    pub(super) fn closing_order(&self, root: cpui::Window) -> Vec<cpui::Window> {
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

    pub(super) fn remove_with_cascade(&mut self, root: cpui::Window) -> bool {
        let closing = self.closing_order(root);
        let before = self.slots.len();
        self.slots.retain(|s| !closing.contains(&s.id));
        self.slots.len() != before
    }

    pub(super) fn run_app_update(&mut self) {
        let plan = self.app.reconcile_windows(&self.open_ids());
        self.apply_open(plan.open);
        for window in plan.close {
            self.remove_with_cascade(window);
        }
        if plan.quit {
            self.quit_requested = true;
        }
    }

    pub(super) fn frame_at_ms(&mut self, ms: u64) {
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

    pub(super) fn frame(&mut self) {
        self.frame_at_ms(self.clock_ms + 250);
    }

    pub(super) fn win_ctx(&self, id: cpui::Window) -> &cpui::Context {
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

    pub(super) fn win_ctx_mut(&mut self, id: cpui::Window) -> &mut cpui::Context {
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

    pub(super) fn click(&mut self, at: CanvasPoint) {
        self.drag((at.0, at.1), (at.0, at.1));
    }

    pub(super) fn drag(&mut self, from: CanvasPoint, to: CanvasPoint) {
        self.drag_in(cpui::Window::MAIN, from, to);
    }

    pub(super) fn click_in(&mut self, win: cpui::Window, at: (f32, f32)) {
        self.drag_in(win, at, at);
    }

    pub(super) fn drag_in(&mut self, win: cpui::Window, from: (f32, f32), to: (f32, f32)) {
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

    pub(super) fn scroll_in(&mut self, win: cpui::Window, at: (f32, f32), delta: f32) {
        let ctx = self.win_ctx_mut(win);
        ctx.input.pointer = Some(at);
        ctx.input.scroll = delta;
        self.frame();
    }

    pub(super) fn key_in(&mut self, win: cpui::Window, key: Key) {
        self.win_ctx_mut(win).input.push_key(key);
        self.frame();
    }

    pub(super) fn shortcut_in(&mut self, win: cpui::Window, shortcut: Shortcut) {
        self.win_ctx_mut(win).input.shortcuts.push(shortcut);
        self.frame();
    }

    /// 模拟系统原生文件/文件夹选择窗口关闭：chosen 为 Some 返回所选路径，为 None 模拟系统无法打开选择器。
    pub(super) fn complete_last_dialog(&mut self, win: cpui::Window, chosen: Option<PathBuf>) {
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

    pub(super) fn type_in(&mut self, win: cpui::Window, text: &str) {
        self.win_ctx_mut(win).input.text.push_str(text);
        self.frame();
    }

    pub(super) fn matching_points(
        &self,
        win: cpui::Window,
        label: &str,
    ) -> Vec<((f32, f32), bool)> {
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

    pub(super) fn label_clickable(&self, win: cpui::Window, label: &str) -> Option<bool> {
        self.matching_points(win, label).first().map(|(_, c)| *c)
    }

    pub(super) fn click_label(&mut self, win: cpui::Window, label: &str) {
        self.click_label_nth(win, label, 0);
    }

    pub(super) fn click_label_nth(&mut self, win: cpui::Window, label: &str, nth: usize) {
        self.frame();
        let points = self.matching_points(win, label);
        assert!(
            points.len() > nth,
            "window {win:?} 中未找到第 {nth} 个标签为 {label:?} 的可点击控件"
        );
        self.click_in(win, points[nth].0);
    }

    /// 模拟系统原生红灯 / 标题栏关闭按钮 / ⌘W（询问 `App::close_requested`）。
    pub(super) fn close_via_system(&mut self, win: cpui::Window) {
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
