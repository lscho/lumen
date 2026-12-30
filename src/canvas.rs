pub(crate) mod actions;
pub(crate) mod input;
pub(crate) mod scene;
pub(crate) mod toolbar;
pub(crate) mod view;

use cpui::IconName;
use cpui::Key;
use cpui::Rect;
use cpui::Shortcut;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CanvasNode {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) kind: String,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) asset_index: usize,
    pub(crate) group_id: Option<String>,
    pub(crate) collapsed: bool,
}

pub(crate) type CanvasPoint = (f32, f32);

pub(crate) enum CanvasDrag {
    Pan {
        start: CanvasPoint,
        origin: CanvasPoint,
        middle: bool,
    },
    Marquee {
        start: CanvasPoint,
        end: CanvasPoint,
        additive: bool,
    },
    Move {
        start: CanvasPoint,
        before: CanvasScene,
        click_selection: Vec<String>,
    },
    Resize {
        start: CanvasPoint,
        size: CanvasPoint,
        before: CanvasScene,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CanvasScene {
    pub(crate) nodes: Vec<CanvasNode>,
    pub(crate) selected: usize,
    #[serde(default)]
    pub(crate) selected_ids: Vec<String>,
    pub(crate) zoom: f32,
    pub(crate) pan_x: f32,
    pub(crate) pan_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanvasLayerMove {
    Up,
    Down,
    Top,
    Bottom,
}

pub(crate) const CANVAS_LAYER_MOVES: [(CanvasLayerMove, IconName, &str); 4] = [
    (CanvasLayerMove::Up, IconName::ArrowUp, "上移一层"),
    (CanvasLayerMove::Down, IconName::ArrowDown, "下移一层"),
    (CanvasLayerMove::Top, IconName::CollapseUp, "移至顶层"),
    (CanvasLayerMove::Bottom, IconName::CollapseDown, "移至底层"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanvasAi {
    Generate,
    Variation,
    Expand,
    Redraw,
    LocalRedraw,
}

impl CanvasAi {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Generate => "生成图片",
            Self::Variation => "生成变体",
            Self::Expand => "扩展画面",
            Self::Redraw => "AI 重绘",
            Self::LocalRedraw => "局部重绘",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanvasAction {
    Preview,
    SaveOriginal,
    Reference,
    SmartLayer,
    Copy,
    Cut,
    Paste,
    Duplicate,
    Move(CanvasLayerMove),
    Fold,
    Delete,
    Ai(CanvasAi),
}

impl CanvasAction {
    pub(crate) fn shortcut(self) -> Option<Shortcut> {
        Some(match self {
            Self::Copy => Shortcut::command('c'),
            Self::Cut => Shortcut::command('x'),
            Self::Paste => Shortcut::command('v'),
            Self::Duplicate => Shortcut::command('d'),
            Self::Move(CanvasLayerMove::Up) => Shortcut::command(']'),
            Self::Move(CanvasLayerMove::Down) => Shortcut::command('['),
            Self::Move(CanvasLayerMove::Top) => Shortcut::new(']'),
            Self::Move(CanvasLayerMove::Bottom) => Shortcut::new('['),
            Self::Delete => Shortcut::new(Key::Delete),
            _ => return None,
        })
    }
}

impl CanvasScene {
    pub(crate) fn normalize_selection(&mut self) {
        if self.nodes.is_empty() {
            self.selected = 0;
            self.selected_ids.clear();
            return;
        }

        let mut ids = Vec::new();
        for id in self.selected_ids.drain(..) {
            if self.nodes.iter().any(|node| node.id == id) && !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.selected_ids = ids;
        self.selected = self
            .selected_ids
            .first()
            .and_then(|id| self.nodes.iter().position(|node| &node.id == id))
            .unwrap_or_default();
    }

    pub(crate) fn set_selection_ids(&mut self, ids: Vec<String>) {
        self.selected_ids = ids;
        self.normalize_selection();
    }

    pub(crate) fn set_selection_id(&mut self, id: &str) {
        self.set_selection_ids(vec![id.to_owned()]);
    }

    pub(crate) fn primary(&self) -> Option<&CanvasNode> {
        let id = self.selected_ids.first()?;
        self.nodes.get(self.selected).filter(|node| &node.id == id)
    }

    pub(crate) fn selection(&self) -> impl Iterator<Item = &CanvasNode> {
        self.nodes
            .iter()
            .filter(|n| self.selected_ids.contains(&n.id))
    }

    pub(crate) fn remove_selection(&mut self) {
        self.nodes
            .retain(|node| !self.selected_ids.contains(&node.id));
        self.set_selection_ids(Vec::new());
    }

    pub(crate) fn insert_copies(&mut self, originals: &[CanvasNode], offset: CanvasPoint) {
        let mut groups = std::collections::HashMap::new();
        let mut ids = Vec::new();
        for original in originals {
            let mut node = original.clone();
            node.id = Uuid::new_v4().to_string();
            node.x += offset.0;
            node.y += offset.1;
            if let Some(group) = &original.group_id {
                let new_group = groups
                    .entry(group)
                    .or_insert_with(|| Uuid::new_v4().to_string());
                node.group_id = Some(new_group.clone());
            }
            ids.push(node.id.clone());
            self.nodes.push(node);
        }
        self.set_selection_ids(ids);
    }

    pub(crate) fn can_move(&self, direction: CanvasLayerMove) -> bool {
        let up = matches!(direction, CanvasLayerMove::Up | CanvasLayerMove::Top);
        self.nodes.windows(2).any(|pair| {
            self.selected_ids.contains(&pair[0].id) == up
                && self.selected_ids.contains(&pair[1].id) != up
        })
    }

    pub(crate) fn move_selection(&mut self, direction: CanvasLayerMove) {
        let selected = |node: &CanvasNode| self.selected_ids.contains(&node.id);
        match direction {
            CanvasLayerMove::Top => self.nodes.sort_by_key(selected),
            CanvasLayerMove::Bottom => self.nodes.sort_by_key(|n| !selected(n)),
            CanvasLayerMove::Up => {
                for i in (1..self.nodes.len()).rev() {
                    if selected(&self.nodes[i - 1]) && !selected(&self.nodes[i]) {
                        self.nodes.swap(i - 1, i);
                    }
                }
            }
            CanvasLayerMove::Down => {
                for i in 1..self.nodes.len() {
                    if selected(&self.nodes[i]) && !selected(&self.nodes[i - 1]) {
                        self.nodes.swap(i - 1, i);
                    }
                }
            }
        }
        self.normalize_selection();
    }

    pub(crate) fn toggle_batches(&mut self) {
        let Some(collapse) = self.primary().map(|node| !node.collapsed) else {
            return;
        };
        let groups: Vec<_> = self
            .selection()
            .filter_map(|n| n.group_id.clone())
            .collect();
        for node in &mut self.nodes {
            if self.selected_ids.contains(&node.id)
                || node.group_id.as_ref().is_some_and(|id| groups.contains(id))
            {
                node.collapsed = collapse;
            }
        }
    }
}

impl Default for CanvasScene {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            selected: 0,
            selected_ids: Vec::new(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

pub(crate) const CANVAS_FIT_TOP: f32 = 158.0;

pub(crate) const CANVAS_FIT_BOTTOM: f32 = 108.0;

pub(crate) const CANVAS_BAR_HEIGHT: f32 = 44.0;

pub(crate) const CANVAS_BOTTOM: f32 = 16.0;

pub(crate) const CANVAS_DOCK_HEIGHT: f32 = 62.0;

pub(crate) fn canvas_union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

pub(crate) fn canvas_marquee(start: CanvasPoint, end: CanvasPoint) -> Rect {
    Rect::new(
        start.0.min(end.0),
        start.1.min(end.1),
        (end.0 - start.0).abs(),
        (end.1 - start.1).abs(),
    )
}

pub(crate) fn canvas_toolbar_position(
    view: CanvasPoint,
    selection: Rect,
    width: f32,
) -> Option<CanvasPoint> {
    let visible = selection.intersect(Rect::new(0.0, 0.0, view.0, view.1));
    if visible.w <= 0.0 || visible.h <= 0.0 {
        return None;
    }
    let x = (visible.x + (visible.w - width) * 0.5).clamp(12.0, (view.0 - width - 12.0).max(12.0));
    let top = 68.0;
    let limit = (view.1 - CANVAS_BOTTOM - CANVAS_DOCK_HEIGHT - CANVAS_BAR_HEIGHT - 12.0).max(top);
    let above = selection.y - CANVAS_BAR_HEIGHT - 34.0;
    let below = selection.bottom() + 16.0;
    let y = if above < top && below <= limit {
        below
    } else {
        above.clamp(top, limit)
    };
    Some((x, y))
}
