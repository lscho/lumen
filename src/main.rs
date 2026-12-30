#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod canvas;
mod history;
mod layer_split;
mod layers;
mod projects;
mod prompts;
mod psd;
mod redraw;
mod settings;
mod storage;
mod studio;
mod theme;
mod update_ui;
mod updates;
mod util;

#[cfg(test)]
mod tests;

use cpui::Appearance;
use cpui::Bitmap;
use cpui::Options;
use cpui::Theme;

use crate::app::state::Workbench;
use crate::storage::store::app_data_dir;
use crate::theme::ACCENT;
use crate::theme::LOGO_PNG;

fn main() -> Result<(), cpui::Error> {
    let dark = Workbench::theme();
    let light = Theme::light()
        .with_accent(ACCENT)
        .with_font_size(14.0)
        .with_radius(10.0);
    let app_icon = Bitmap::from_png(LOGO_PNG).expect("lumen-logo");
    let options = Options::new("Lumen · AI 生图工作台")
        .size(1440, 920)
        .min_size(980, 680)
        .appearance(Appearance::Dark)
        .themes(light, dark)
        .icon(app_icon)
        .app_id("ai.lumen.workbench")
        .locale(cpui::Locale::zh_cn());
    let workbench = Workbench::new(app_data_dir());
    updates::start(workbench.auto_check_update);
    let result = cpui::run(options, workbench);
    if result.is_ok() {
        updates::after_exit();
    }
    result
}
