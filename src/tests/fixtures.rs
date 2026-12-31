use super::harness::*;
use crate::app::config::Channel;
use crate::app::config::PromptTemplate;
use crate::app::config::default_channel_granularities;
use crate::app::state::Workbench;
use crate::app::window_spec::template_picker_window_id;
use crate::canvas::CanvasNode;
use crate::canvas::CanvasScene;
use crate::layers;
use crate::theme::LOGO_PNG;
use cpui::Bitmap;
use cpui::Key;
use std::fs;
use std::path::Path;

pub(super) fn fixture_canvas_scene() -> CanvasScene {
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

pub(super) fn test_bitmap() -> Bitmap {
    Bitmap::from_png(LOGO_PNG).expect("test logo png")
}

pub(super) fn seed_prompt_library_fixtures(app: &mut Workbench) {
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
pub(super) fn seed_selected_node_with_bitmap(test: &mut CanvasTest) {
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

pub(super) fn category_row_y_in_picker(test: &CanvasTest, category: &str) -> f32 {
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

pub(super) fn count_files_recursive(dir: &Path) -> usize {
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

pub(super) fn studio_panel_point(test: &CanvasTest, label: &str) -> Option<(f32, f32)> {
    test.matching_points(cpui::Window::MAIN, label)
        .into_iter()
        .map(|(pt, _)| pt)
        .find(|(x, y)| *x < 360.0 && *y > 118.0 && *y < 782.0)
}

pub(super) fn ensure_studio_label_visible(test: &mut CanvasTest, label: &str) {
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

pub(super) fn click_studio_label(test: &mut CanvasTest, label: &str) {
    ensure_studio_label_visible(test, label);
    let pt = studio_panel_point(test, label).unwrap();
    test.click_in(cpui::Window::MAIN, pt);
}

pub(super) fn replace_studio_input(test: &mut CanvasTest, label: &str, text: &str) {
    ensure_studio_label_visible(test, label);
    let pt = studio_panel_point(test, label).unwrap();
    test.click_in(cpui::Window::MAIN, pt);
    test.key_in(cpui::Window::MAIN, Key::SelectAll);
    test.type_in(cpui::Window::MAIN, text);
}

pub(super) fn multi_model_channel(
    id: &str,
    name: &str,
    protocol: &str,
    models: &[&str],
) -> Channel {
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
        max_concurrency: 3,
    }
}

pub(super) fn scroll_window_to_label(
    test: &mut CanvasTest,
    win: cpui::Window,
    label: &str,
    max_y: f32,
) -> (f32, f32) {
    for index in 0..40 {
        let found = test
            .matching_points(win, label)
            .into_iter()
            .map(|(point, _)| point)
            .find(|(x, y)| *x > 20.0 && *y > 20.0 && *y < max_y);
        if let Some(point) = found {
            return point;
        }
        let delta = if index < 18 { 160.0 } else { -160.0 };
        test.scroll_in(win, (320.0, 320.0), delta);
    }
    panic!("窗口 {win:?} 中未找到可见标签 {label:?}");
}

pub(super) fn storage_test_png_bytes() -> Vec<u8> {
    // 使用正常尺寸的渐变图，避免与上游极小占位图（8×6 灰图）冲突而被生成链路过滤。
    let (w, h) = (64_u32, 48_u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[(x * 4) as u8, (y * 5) as u8, 160, 255]);
        }
    }
    layers::encode_png(w, h, &rgba).unwrap()
}

pub(super) fn png_dummy() -> Vec<u8> {
    layers::encode_png(4, 4, &[1, 2, 3, 255].repeat(16)).unwrap()
}
