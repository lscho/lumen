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

use cpui::Bitmap;
use cpui::Options;

use crate::app::state::Workbench;
use crate::storage::store::app_data_dir;
use crate::theme::LOGO_PNG;

fn main() -> Result<(), cpui::Error> {
    let light = Workbench::light_theme();
    let dark = Workbench::theme();
    let app_icon = Bitmap::from_png(LOGO_PNG).expect("lumen-logo");
    // 先读取本地状态，让启动外观（浅色 / 深色 / 跟随系统）在首个窗口创建前即生效。
    let workbench = Workbench::new(app_data_dir());
    let options = Options::new("Lumen · AI 生图工作台")
        .size(1440, 920)
        .min_size(980, 680)
        .appearance(workbench.appearance_option())
        .themes(light, dark)
        .icon(app_icon)
        .app_id("ai.lumen.workbench")
        .locale(cpui::Locale::zh_cn());
    updates::start(workbench.auto_check_update);
    let result = cpui::run(options, workbench);
    if result.is_ok() {
        updates::after_exit();
    }
    result
}
