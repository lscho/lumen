use cpui::IconName;
use cpui::Theme;
use cpui::Ui;

use crate::app::config::GRANULARITY_OPTIONS;
use crate::app::config::merge_model_lists;
use crate::app::config::sanitize_granularities;
use crate::settings::SETTINGS_CONTROL_WIDTH;
use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BORDER;
use crate::theme::PANEL;
use crate::theme::SUBTEXT;

/// 设置页「支持粒度」勾选色块行，返回本次点击的粒度值（1K/2K/4K/8K）。
pub(crate) fn settings_granularity_chips(ui: &mut Ui<'_>, selected: &[String]) -> Option<String> {
    let mut clicked = None;
    ui.column().w(SETTINGS_CONTROL_WIDTH).children(|ui| {
        ui.grid_cols(4).w_fill().gap(6).children(|ui| {
            for option in GRANULARITY_OPTIONS {
                let active = selected.iter().any(|value| value == option);
                let mut chip_theme = ui.theme();
                chip_theme.radius = 7.0;
                chip_theme.control_height = 32.0;
                chip_theme.font_size = 13.0;
                chip_theme.secondary = ACCENT_DARK;
                chip_theme.secondary_foreground = ACCENT;
                chip_theme.surface = PANEL;
                chip_theme.border_strong = BORDER;
                chip_theme.foreground = SUBTEXT;
                if ui.with_theme(chip_theme, |ui| {
                    ui.button(option)
                        .variant(if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Outline
                        })
                        .aria_label(format!("支持粒度 {option}"))
                        .w_fill()
                        .clicked()
                }) {
                    clicked = Some(option.to_string());
                }
            }
        });
    });
    clicked
}

pub(crate) struct ModelEditorConfig<'a> {
    pub(crate) id_prefix: &'a str,
    pub(crate) fetch_aria_label: &'a str,
    pub(crate) control_theme: Theme,
    pub(crate) btn_theme: Theme,
    pub(crate) show_fetch: bool,
    pub(crate) protect_last: bool,
    pub(crate) fetch_busy: bool,
    pub(crate) this_fetch_busy: bool,
}

#[derive(Default)]
pub(crate) struct ModelEditorResult {
    pub(crate) added: Vec<String>,
    pub(crate) removed: Vec<String>,
    pub(crate) add_requested: bool,
    pub(crate) fetch_requested: bool,
}

pub(crate) fn settings_model_editor(
    ui: &mut Ui<'_>,
    selected: &mut Vec<String>,
    candidates: &mut Vec<String>,
    manual_input: &mut String,
    config: ModelEditorConfig<'_>,
) -> ModelEditorResult {
    *candidates = merge_model_lists(candidates, selected);
    let option_pairs: Vec<(String, String)> = candidates
        .iter()
        .map(|model| (model.clone(), model.clone()))
        .collect();
    let previous = selected.clone();
    let protected = if config.protect_last && selected.len() <= 1 {
        selected.clone()
    } else {
        Vec::new()
    };
    let mut result = ModelEditorResult::default();

    ui.column().w(SETTINGS_CONTROL_WIDTH).gap(7).children(|ui| {
        ui.with_theme(config.control_theme, |ui| {
            ui.multi_combobox(selected, &option_pairs)
                .placeholder("选择或取消模型")
                .disabled_options(&protected)
                .w_fill()
                .aria_label(format!("{}模型多选", config.id_prefix))
                .response();
        });
        result.added = selected
            .iter()
            .filter(|model| !previous.contains(*model))
            .cloned()
            .collect();
        result.removed = previous
            .iter()
            .filter(|model| !selected.contains(*model))
            .cloned()
            .collect();

        ui.row().w_fill().gap(6).items_center().children(|ui| {
            let input_response = ui.with_theme(config.control_theme, |ui| {
                ui.text_input(manual_input)
                    .placeholder("输入模型 ID")
                    .aria_label(format!("{}模型输入", config.id_prefix))
                    .w_fill()
                    .response()
            });
            result.add_requested = input_response.submitted();
            if ui.with_theme(config.btn_theme, |ui| {
                ui.button("添加")
                    .icon(IconName::Plus)
                    .variant(cpui::ButtonVariant::Secondary)
                    .small()
                    .aria_label(format!("{}添加模型", config.id_prefix))
                    .clicked()
            }) {
                result.add_requested = true;
            }
        });

        if config.show_fetch {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                if ui.with_theme(config.btn_theme, |ui| {
                    ui.button("获取模型")
                        .icon(IconName::Refresh)
                        .variant(cpui::ButtonVariant::Secondary)
                        .small()
                        .loading(config.this_fetch_busy)
                        .disabled(config.fetch_busy && !config.this_fetch_busy)
                        .aria_label(config.fetch_aria_label)
                        .clicked()
                }) {
                    result.fetch_requested = true;
                }
                ui.text("仅保留 gpt-image")
                    .text_size(11)
                    .text_color(SUBTEXT)
                    .line_clamp(1);
            });
        }
    });

    result
}

pub(crate) struct StorageEditorConfig<'a> {
    pub(crate) aria_prefix: &'a str,
    pub(crate) placeholder: &'a str,
    pub(crate) control_theme: Theme,
    pub(crate) btn_theme: Theme,
    pub(crate) dirty: bool,
}

#[derive(Default)]
pub(crate) struct StorageEditorResult {
    pub(crate) apply_value: Option<String>,
    pub(crate) pick_requested: bool,
}

/// 设置页「存储」行右侧目录编辑器：路径输入框（回车生效）+ 按需「保存」+ 纯图标「选择」目录按钮。
pub(crate) fn settings_storage_editor(
    ui: &mut Ui<'_>,
    input: &mut String,
    config: StorageEditorConfig<'_>,
) -> StorageEditorResult {
    let mut result = StorageEditorResult::default();
    ui.row()
        .w(SETTINGS_CONTROL_WIDTH)
        .gap(6)
        .items_center()
        .children(|ui| {
            let response = ui.with_theme(config.control_theme, |ui| {
                ui.text_input(input)
                    .placeholder(config.placeholder)
                    .aria_label(format!("{}路径输入", config.aria_prefix))
                    .w_fill()
                    .response()
            });
            if response.submitted() {
                result.apply_value = Some(input.clone());
            }
            if config.dirty
                && ui.with_theme(config.btn_theme, |ui| {
                    ui.button("保存")
                        .icon(IconName::Check)
                        .variant(cpui::ButtonVariant::Secondary)
                        .small()
                        .aria_label(format!("保存{}", config.aria_prefix))
                        .clicked()
                })
            {
                result.apply_value = Some(input.clone());
            }
            if ui.with_theme(config.btn_theme, |ui| {
                ui.button("选择目录")
                    .icon(IconName::FolderOpen)
                    .icon_only()
                    .variant(cpui::ButtonVariant::Secondary)
                    .small()
                    .tooltip("选择保存目录")
                    .aria_label(format!("选择{}", config.aria_prefix))
                    .clicked()
            }) {
                result.pick_requested = true;
            }
        });
    result
}

/// 切换勾选列表中的某个粒度；至少保留一项，结果按 1K→8K 顺序去重排列。
pub(crate) fn toggle_granularity_in_list(list: &mut Vec<String>, target: &str) {
    if list.iter().any(|value| value == target) {
        if list.len() > 1 {
            list.retain(|value| value != target);
        }
    } else {
        list.push(target.to_string());
    }
    *list = sanitize_granularities(list);
}
