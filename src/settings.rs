pub(crate) mod data;
pub(crate) mod key_dialog;
pub(crate) mod widgets;

use cpui::Color;
use cpui::FileDialog;
use cpui::IconName;
use cpui::Key;
use cpui::Theme;
use cpui::Ui;
use std::time::Duration;

use crate::app::config::ModelFetchTarget;
use crate::app::config::default_interface_granularities;
use crate::app::delete::DeleteTarget;
use crate::app::state::Workbench;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::settings_window_options;
use crate::settings::widgets::ModelEditorConfig;
use crate::settings::widgets::ModelEditorResult;
use crate::settings::widgets::StorageEditorConfig;
use crate::settings::widgets::settings_granularity_chips;
use crate::settings::widgets::settings_model_editor;
use crate::settings::widgets::settings_storage_editor;
use crate::settings::widgets::toggle_granularity_in_list;
use crate::storage::credentials::CredentialStore;
use crate::storage::paths::default_download_dir;
use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BG;
use crate::theme::GREEN;
use crate::theme::GREEN_BG;
use crate::theme::MUTED;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::settings_button_theme;
use crate::theme::settings_control_theme;

/// 设置页右侧输入/选择/粒度控件的统一宽度，保证同一列左右边缘对齐。
pub(crate) const SETTINGS_CONTROL_WIDTH: f32 = 347.0;

pub(crate) fn settings_notice_color(note: &str) -> Color {
    if note.contains("失败")
        || note.contains("请先")
        || note.contains("请填写")
        || note.contains("请至少")
        || note.contains("请输入")
        || note.contains("已经存在")
        || note.contains("未发现")
        || note.contains("中断")
    {
        WARNING_COLOR
    } else if note.contains("正在") {
        ACCENT
    } else {
        GREEN
    }
}

/// 组标题行：高 28（含与分组的间距）、13px 淡色字，左缘与分组卡片左缘对齐。
pub(crate) fn settings_group_heading(ui: &mut Ui<'_>, title: &str) {
    ui.row().w_fill().h(28).items_center().children(|ui| {
        ui.text(title).text_size(13).text_color(SUBTEXT);
    });
}

/// 组内分隔线：1px 细线，左右各内缩 14（与行内文字左缘对齐）。
pub(crate) fn settings_divider(ui: &mut Ui<'_>) {
    ui.column().w_fill().h(1).mx(14).bg(SETTINGS_DIVIDER);
}

pub(crate) fn settings_search_input(ui: &mut Ui<'_>, query: &mut String, theme: Theme) {
    ui.with_theme(theme, |ui| {
        ui.text_input(query)
            .placeholder("搜索设置")
            .icon(IconName::Search)
            .w_fill();
    });
}

impl Workbench {
    pub(crate) fn draw_settings(&mut self, ui: &mut Ui<'_>) {
        if self.settings_section == "通道"
            || !matches!(
                self.settings_section.as_str(),
                "接口" | "存储" | "外观" | "数据" | "关于"
            )
        {
            self.settings_section = "接口".into();
        }
        let control_theme = settings_control_theme(ui.theme());
        let mut nav_theme = ui.theme();
        nav_theme.row_height = 36.0;
        nav_theme.radius_sm = 8.0;
        nav_theme.muted = Color::hex(0x363842);
        nav_theme.foreground = TEXT;
        nav_theme.muted_foreground = SUBTEXT;
        nav_theme.font_size = 15.0;
        let query = self.settings_query.trim().to_lowercase();
        let sections = [
            (
                "接口",
                "接口 通道 模型 多模型 获取模型 gpt-image 协议 密钥 api 地址 供应商 默认 接口地址 粒度 清晰度 分辨率 1K 2K 4K 8K",
                IconName::Server,
            ),
            (
                "存储",
                "存储 保存 下载 位置 路径 目录 文生图 图生图 默认文件夹 downloads storage",
                IconName::HardDrive,
            ),
            (
                "外观",
                "外观 主题 深色 语言 中文 界面 交互 偏好",
                IconName::Palette,
            ),
            (
                "数据",
                "数据 资料库 备份 恢复 sqlite 路径 位置 导出 备份位置",
                IconName::Database,
            ),
            (
                "关于",
                "关于 版本 框架 cpui 许可 版权 信息 更新 升级 自动更新 检查更新",
                IconName::Info,
            ),
        ];
        let visible: Vec<(&'static str, IconName)> = sections
            .iter()
            .filter(|(label, keywords, _)| {
                query.is_empty()
                    || label.to_lowercase().contains(query.as_str())
                    || keywords.contains(query.as_str())
            })
            .map(|(label, _, icon)| (*label, *icon))
            .collect();
        if !query.is_empty()
            && !visible
                .iter()
                .any(|(label, _)| *label == self.settings_section.as_str())
            && let Some((first, _)) = visible.first()
        {
            self.settings_section = (*first).to_string();
        }
        let section_before = self.settings_section.clone();

        let mut add_interface = false;
        let mut remove_interface_id: Option<String> = None;
        let mut default_interface: Option<String> = None;
        let mut new_interface_granularity_click: Option<String> = None;
        let mut storage_apply: Option<(bool, String)> = None;
        let mut storage_pick: Option<bool> = None;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    ui.column()
                        .w(210)
                        .h_fill()
                        .gap(0)
                        .bg(SURFACE)
                        .children(|ui| {
                            if cfg!(target_os = "macos") {
                                // 顶部留给系统原生红绿灯，可拖动窗口、双击缩放（CPUI integrated_title_bar）。
                                let bar_h = ui.title_bar_insets().height.max(32.0);
                                ui.row()
                                    .w_fill()
                                    .h(bar_h)
                                    .bg(SURFACE)
                                    .drag_window()
                                    .children(|_| {});
                            }
                            ui.row()
                                .w_fill()
                                .h(56)
                                .px(12)
                                .items_center()
                                .children(|ui| {
                                    settings_search_input(
                                        ui,
                                        &mut self.settings_query,
                                        control_theme,
                                    );
                                });
                            ui.column()
                                .w_fill()
                                .h_fill()
                                .px(8)
                                .pt(4)
                                .pb(12)
                                .gap(4)
                                .children(|ui| {
                                    ui.with_theme(nav_theme, |ui| {
                                        for (label, icon) in &visible {
                                            ui.sidebar_item(
                                                &mut self.settings_section,
                                                (*label).to_string(),
                                                *label,
                                            )
                                            .icon(*icon);
                                        }
                                    });
                                    if visible.is_empty() {
                                        ui.row().w_fill().px(8).py(8).children(|ui| {
                                            ui.text("没有匹配的设置")
                                                .text_size(13)
                                                .text_color(SUBTEXT);
                                        });
                                    }
                                    ui.spacer();
                                    ui.column().w_fill().px(8).pt(16).gap(4).children(|ui| {
                                        ui.text("LUMEN")
                                            .text_size(13)
                                            .font_semibold()
                                            .text_color(ACCENT);
                                        ui.text("本地优先的 AI 生图工作台")
                                            .text_size(13)
                                            .text_color(SUBTEXT);
                                    });
                                });
                        });

                    ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(56)
                            .pl(20)
                            .pr(14)
                            .items_center()
                            .gap(8)
                            .drag_window()
                            .children(|ui| {
                                ui.text("设置").text_size(15).text_color(SUBTEXT);
                                ui.icon(IconName::ChevronRight)
                                    .size(14)
                                    .text_color(SUBTEXT);
                                ui.text(self.settings_section.as_str())
                                    .font_semibold()
                                    .text_size(15)
                                    .text_color(TEXT);
                            });
                        ui.scroll()
                            .w_fill()
                            .h_fill()
                            .px(20)
                            .pt(4)
                            .pb(24)
                            .gap(16)
                            .children(|ui| match self.settings_section.as_str() {
                                "外观" => {
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "界面");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .h(48)
                                                    .px(14)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.text("界面主题").text_size(15).text_color(TEXT);
                                                        ui.spacer();
                                                        ui.text("深色专业工作台")
                                                            .text_size(14)
                                                            .text_color(SUBTEXT);
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .h(48)
                                                    .px(14)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.text("界面语言").text_size(15).text_color(TEXT);
                                                        ui.spacer();
                                                        ui.text("简体中文")
                                                            .text_size(14)
                                                            .text_color(SUBTEXT);
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("交互提示")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text(
                                                                "画布拖动、生成状态和本地保存提示会在工作区内显示。",
                                                            )
                                                            .text_size(13)
                                                            .text_color(SUBTEXT);
                                                        });
                                                    });
                                            });
                                    });
                                }
                                "存储" => {
                                    let btn_theme = settings_button_theme(ui.theme());
                                    let default_dir = default_download_dir();
                                    let default_display = default_dir.to_string_lossy().into_owned();
                                    let notice = self.settings_notice.clone();
                                    let t2i_dirty = self.text_to_image_dir_input.trim()
                                        != self
                                            .text_to_image_storage_dir()
                                            .to_string_lossy()
                                            .as_ref();
                                    let i2i_dirty = self.image_to_image_dir_input.trim()
                                        != self
                                            .image_to_image_storage_dir()
                                            .to_string_lossy()
                                            .as_ref();

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "默认保存位置");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("文生图保存位置")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("文字生成图片的保存目录，默认保存到系统下载目录")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        let result = settings_storage_editor(
                                                            ui,
                                                            &mut self.text_to_image_dir_input,
                                                            StorageEditorConfig {
                                                                aria_prefix: "文生图存储位置",
                                                                placeholder: &default_display,
                                                                control_theme,
                                                                btn_theme,
                                                                dirty: t2i_dirty,
                                                            },
                                                        );
                                                        if let Some(value) = result.apply_value {
                                                            storage_apply = Some((false, value));
                                                        }
                                                        if result.pick_requested {
                                                            storage_pick = Some(false);
                                                        }
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("图生图保存位置")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text(
                                                                "图生图与局部重绘结果保存目录，默认为下载目录",
                                                            )
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        let result = settings_storage_editor(
                                                            ui,
                                                            &mut self.image_to_image_dir_input,
                                                            StorageEditorConfig {
                                                                aria_prefix: "图生图存储位置",
                                                                placeholder: &default_display,
                                                                control_theme,
                                                                btn_theme,
                                                                dirty: i2i_dirty,
                                                            },
                                                        );
                                                        if let Some(value) = result.apply_value {
                                                            storage_apply = Some((true, value));
                                                        }
                                                        if result.pick_requested {
                                                            storage_pick = Some(true);
                                                        }
                                                    });
                                            });
                                    });
                                    ui.row().w_fill().px(4).pt(10).children(|ui| {
                                        if let Some(note) = &notice {
                                            ui.text(note)
                                                .text_size(13)
                                                .text_color(settings_notice_color(note))
                                                .line_clamp(2);
                                        } else {
                                            ui.text(
                                                "修改立即生效，仅影响之后生成的图片；已保存的图片、画布项目与资料库索引不会被移动。",
                                            )
                                            .text_size(12)
                                            .text_color(SUBTEXT.alpha(0.7))
                                            .line_clamp(2);
                                        }
                                    });
                                }
                                "数据" => {
                                    let btn_theme = settings_button_theme(ui.theme());
                                    let root_display = self.store.root.to_string_lossy().to_string();
                                    let notice = self.settings_notice.clone();
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "本地资料库");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("资料库位置")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text(
                                                                "SQLite、生成图片、参考图和提示词模板都保存在本机。",
                                                            )
                                                            .text_size(13)
                                                            .text_color(SUBTEXT);
                                                        });
                                                        ui.text(&root_display)
                                                            .text_size(13)
                                                            .text_color(SUBTEXT)
                                                            .truncate()
                                                            .w(230);
                                                    });
                                            });
                                    });
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "备份与恢复");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("整库备份")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("包含本地状态和 SQLite 记录，不包含系统凭据管理器中的 API Key。")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT);
                                                        });
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("立即备份")
                                                                .icon(IconName::Save)
                                                                .variant(cpui::ButtonVariant::Secondary)
                                                                .clicked()
                                                        }) {
                                                            self.backup_library();
                                                        }
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("恢复最近备份")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            if let Some(note) = &notice {
                                                                ui.text(note.as_str())
                                                                    .text_size(13)
                                                                    .text_color(settings_notice_color(
                                                                        note,
                                                                    ));
                                                            } else {
                                                                ui.text("从最近一次本地备份恢复应用状态与资料库记录。")
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT);
                                                            }
                                                        });
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("恢复备份")
                                                                .icon(IconName::History)
                                                                .variant(cpui::ButtonVariant::Secondary)
                                                                .clicked()
                                                        }) {
                                                            self.restore_latest_backup();
                                                        }
                                                    });
                                            });
                                    });
                                }
                                "关于" => {
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.column()
                                                .w_fill()
                                                .py(24)
                                                .gap(10)
                                                .items_center()
                                                .children(|ui| {
                                                    ui.image(&self.logo).size(64, 64).alt("Lumen");
                                                    ui.text("Lumen")
                                                        .font_semibold()
                                                        .text_size(24)
                                                        .text_color(TEXT);
                                                    ui.text(format!(
                                                        "版本 {} · 本地优先的 AI 生图工作台",
                                                        env!("CARGO_PKG_VERSION")
                                                    ))
                                                    .text_size(14)
                                                    .text_color(SUBTEXT);
                                                });
                                        });
                                    self.draw_software_update_card(ui);
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "关于 Lumen");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                for (label, value, color) in [
                                                    ("版本", env!("CARGO_PKG_VERSION").to_string(), SUBTEXT),
                                                    ("UI 框架", "CPUI 0.2.0".to_string(), SUBTEXT),
                                                    ("数据策略", "本地保存".to_string(), GREEN),
                                                ] {
                                                    if label != "版本" {
                                                        settings_divider(ui);
                                                    }
                                                    ui.row()
                                                        .w_fill()
                                                        .h(48)
                                                        .px(14)
                                                        .items_center()
                                                        .children(|ui| {
                                                            ui.text(label).text_size(15).text_color(TEXT);
                                                            ui.spacer();
                                                            ui.text(&value)
                                                                .text_size(14)
                                                                .text_color(color);
                                                        });
                                                }
                                            });
                                    });
                                    ui.row().w_fill().justify_center().children(|ui| {
                                        ui.text("所有生成记录、提示词模板和画布文档均保存在本机")
                                            .text_size(13)
                                            .text_color(SUBTEXT);
                                    });
                                }
                                "接口" => {
                                    self.normalize_model_for_channel();
                                    let btn_theme = settings_button_theme(ui.theme());
                                    let mut delete_theme = btn_theme;
                                    delete_theme.secondary_foreground = Color::hex(0xF27D88);
                                    let notice = self.settings_notice.clone();
                                    let busy = self.connection_busy;
                                    let model_fetch_busy = self.model_fetch_busy;
                                    let model_fetch_target = self.model_fetch_target.clone();
                                    let channel_count = self.store.state.channels.len();

                                    let channel_choices: Vec<(String, String)> = self
                                        .store
                                        .state
                                        .channels
                                        .iter()
                                        .map(|channel| {
                                            (channel.name.clone(), channel.name.clone())
                                        })
                                        .collect();
                                    let default_model_options: Vec<(String, String)> = self
                                        .selected_channel_config()
                                        .map(|channel| {
                                            channel
                                                .available_models()
                                                .into_iter()
                                                .map(|model| (model.clone(), model))
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    let mut default_channel_value = self.channel.clone();
                                    let mut default_model_value = self.model.clone();
                                    let mut default_channel_changed = false;
                                    let mut default_model_changed = false;

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "默认接口");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                if channel_count == 0 {
                                                    ui.row()
                                                        .w_fill()
                                                        .h(48)
                                                        .px(14)
                                                        .items_center()
                                                        .children(|ui| {
                                                            ui.text("还没有可用接口，请先在下方添加接口。")
                                                                .text_size(14)
                                                                .text_color(SUBTEXT);
                                                        });
                                                } else {
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(12)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column().w_fill().gap(8).children(|ui| {
                                                                ui.text("默认生图接口")
                                                                    .text_size(15)
                                                                    .text_color(TEXT);
                                                                ui.text("文生图与图生图默认使用的接口")
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            });
                                                            if ui.with_theme(control_theme, |ui| {
                                                                ui.select(
                                                                    &mut default_channel_value,
                                                                    &channel_choices,
                                                                )
                                                                .aria_label("默认生图接口选择")
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .changed()
                                                            }) {
                                                                default_channel_changed = true;
                                                            }
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(12)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column().w_fill().gap(8).children(|ui| {
                                                                ui.text("默认生图模型")
                                                                    .text_size(15)
                                                                    .text_color(TEXT);
                                                                ui.text("当前接口下的默认模型，也可在工作台临时切换")
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            });
                                                            if default_model_options.is_empty() {
                                                                ui.text("未配置模型")
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT)
                                                                    .w(SETTINGS_CONTROL_WIDTH);
                                                            } else if ui.with_theme(control_theme, |ui| {
                                                                ui.select(
                                                                    &mut default_model_value,
                                                                    &default_model_options,
                                                                )
                                                                .aria_label("默认生图模型选择")
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .changed()
                                                            }) {
                                                                default_model_changed = true;
                                                            }
                                                        });
                                                }
                                            });
                                    });
                                    if default_channel_changed {
                                        self.channel = default_channel_value;
                                        self.normalize_model_for_channel();
                                        self.normalize_resolution_for_channel();
                                        self.save();
                                    }
                                    if default_model_changed
                                        && default_model_options
                                            .iter()
                                            .any(|(value, _)| value == &default_model_value)
                                    {
                                        self.model = default_model_value;
                                        if let Some(channel) = self
                                            .store
                                            .state
                                            .channels
                                            .iter_mut()
                                            .find(|channel| channel.name == self.channel)
                                        {
                                            channel.model = self.model.clone();
                                        }
                                        self.save();
                                    }

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "新增接口");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("接口名称")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("用于在列表中识别该接口")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        ui.with_theme(control_theme, |ui| {
                                                            ui.text_input(&mut self.interface_name)
                                                                .placeholder("例如：主力生图接口")
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .aria_label("新增接口名称");
                                                        });
                                                    });
                                                settings_divider(ui);

                                                let protocol_choices = [
                                                    ("openai_compatible".to_string(), "OpenAI 兼容"),
                                                    ("gemini_native".to_string(), "Gemini 原生"),
                                                ];
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("接口协议")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("OpenAI Images 兼容或 Gemini 原生协议")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        let protocol_changed = ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut self.interface_protocol,
                                                                &protocol_choices,
                                                            )
                                                            .aria_label("新增接口协议选择")
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .changed()
                                                        });
                                                        if protocol_changed {
                                                            self.interface_granularities =
                                                                default_interface_granularities(
                                                                    &self.interface_protocol,
                                                                );
                                                            self.interface_models.clear();
                                                            self.interface_model_options.clear();
                                                            self.interface_model.clear();
                                                        }
                                                    });
                                                settings_divider(ui);

                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("接口地址")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("Base URL，例如 https://api.openai.com/v1")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        ui.with_theme(control_theme, |ui| {
                                                            ui.text_input(&mut self.interface_url)
                                                                .placeholder("https://api.openai.com/v1")
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .aria_label("新增接口地址");
                                                        });
                                                    });
                                                settings_divider(ui);

                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("API 密钥")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("必填，获取模型时使用；仅保存在系统凭据管理器")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        ui.with_theme(control_theme, |ui| {
                                                            ui.text_input(&mut self.interface_key)
                                                                .placeholder("sk-...")
                                                                .password()
                                                                .revealable()
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .aria_label("新增接口 API Key");
                                                        });
                                                    });
                                                settings_divider(ui);

                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_start()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().pt(7).gap(8).children(|ui| {
                                                            ui.text("支持模型")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("支持多个模型，可下拉勾选或在下方手动添加")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        let is_openai =
                                                            self.interface_protocol == "openai_compatible";
                                                        let new_fetch_target =
                                                            ModelFetchTarget::NewInterface;
                                                        let this_fetch_busy = model_fetch_busy
                                                            && model_fetch_target.as_ref()
                                                                == Some(&new_fetch_target);
                                                        let edit_result = settings_model_editor(
                                                            ui,
                                                            &mut self.interface_models,
                                                            &mut self.interface_model_options,
                                                            &mut self.interface_model,
                                                            ModelEditorConfig {
                                                                id_prefix: "新增接口",
                                                                fetch_aria_label: "获取模型",
                                                                control_theme,
                                                                btn_theme,
                                                                show_fetch: is_openai,
                                                                protect_last: false,
                                                                fetch_busy: model_fetch_busy,
                                                                this_fetch_busy,
                                                            },
                                                        );
                                                        if edit_result.add_requested {
                                                            self.add_interface_model_input();
                                                        }
                                                        if edit_result.fetch_requested {
                                                            let base_url = self.interface_url.clone();
                                                            let api_key = self.interface_key.clone();
                                                            self.start_model_fetch(
                                                                new_fetch_target,
                                                                base_url,
                                                                api_key,
                                                            );
                                                        }
                                                    });
                                                settings_divider(ui);

                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("支持粒度")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("勾选后工作台参数面板只显示这些清晰度档位")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        new_interface_granularity_click =
                                                            settings_granularity_chips(
                                                                ui,
                                                                &self.interface_granularities,
                                                            );
                                                    });
                                                settings_divider(ui);

                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("凭据与保存")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            if let Some(note) = &notice {
                                                                ui.text(note.as_str())
                                                                    .text_size(13)
                                                                    .text_color(settings_notice_color(note))
                                                                    .line_clamp(2);
                                                            } else {
                                                                ui.text("需填写 API Key 和至少一个模型，密钥不会写入配置文件")
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            }
                                                        });
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("添加接口")
                                                                .icon(IconName::Plus)
                                                                .primary()
                                                                .clicked()
                                                        }) {
                                                            add_interface = true;
                                                        }
                                                    });
                                            });
                                    });

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(
                                            ui,
                                            &format!("接口配置（{channel_count}）"),
                                        );
                                        ui.column().w_fill().gap(12).children(|ui| {
                                            if channel_count == 0 {
                                                ui.column()
                                                    .w_fill()
                                                    .gap(0)
                                                    .rounded(12)
                                                    .bg(SURFACE)
                                                    .children(|ui| {
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(12)
                                                            .items_center()
                                                            .children(|ui| {
                                                                ui.text("还没有接口，请在上方填写后点击添加接口。")
                                                                    .text_size(14)
                                                                    .text_color(SUBTEXT);
                                                            });
                                                    });
                                            }
                                            for index in 0..channel_count {
                                                let channel =
                                                    self.store.state.channels[index].clone();
                                                let channel_id = channel.id.clone();
                                                let channel_name = channel.name.clone();
                                                let is_default = self.channel == channel.name;
                                                let mut endpoint = channel.base_url.clone();
                                                let mut endpoint_changed = false;
                                                let mut card_granularity_click: Option<String> = None;
                                                let mut open_key_dialog = false;
                                                let mut test_connection = false;
                                                let mut card_model_fetch = false;
                                                let mut default_card_model_changed = false;
                                                let mut model_edit = ModelEditorResult::default();
                                                let mut models = channel.available_models();
                                                let mut model_candidates = models.clone();
                                                let default_card_model_options: Vec<(String, String)> =
                                                    models
                                                        .iter()
                                                        .map(|model| (model.clone(), model.clone()))
                                                        .collect();
                                                let mut default_card_model = channel.default_model();
                                                let mut model_input = self
                                                    .channel_model_inputs
                                                    .get(&channel_id)
                                                    .cloned()
                                                    .unwrap_or_default();
                                                let id_prefix = format!("接口{channel_name}");
                                                let fetch_aria = format!("{id_prefix}获取模型");
                                                let is_openai = !channel
                                                    .protocol_name()
                                                    .to_ascii_lowercase()
                                                    .contains("gemini");
                                                let fetch_target =
                                                    ModelFetchTarget::Channel(channel_id.clone());
                                                let this_fetch_busy = model_fetch_busy
                                                    && model_fetch_target.as_ref()
                                                        == Some(&fetch_target);
                                                let card_notice = self
                                                    .settings_notice
                                                    .as_ref()
                                                    .filter(|note| note.contains(&channel_name))
                                                    .cloned();
                                                let model_summary = if models.len() > 1 {
                                                    format!("{} 个模型 · 当前 {}", models.len(), channel.default_model())
                                                } else {
                                                    channel.default_model()
                                                };

                                                ui.column()
                                                    .w_fill()
                                                    .gap(0)
                                                    .rounded(12)
                                                    .bg(SURFACE)
                                                    .children(|ui| {
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(12)
                                                            .items_center()
                                                            .gap(12)
                                                            .children(|ui| {
                                                                ui.column()
                                                                    .w_fill()
                                                                    .gap(4)
                                                                    .children(|ui| {
                                                                        ui.text(&channel.name)
                                                                            .font_semibold()
                                                                            .text_size(15)
                                                                            .text_color(TEXT)
                                                                            .truncate()
                                                                            .w_fill();
                                                                        ui.text(format!(
                                                                            "{} · {}",
                                                                            channel.kind, model_summary
                                                                        ))
                                                                        .text_size(13)
                                                                        .text_color(SUBTEXT)
                                                                        .truncate()
                                                                        .w_fill();
                                                                    });
                                                                if is_default {
                                                                    ui.row()
                                                                        .px(9)
                                                                        .py(3)
                                                                        .rounded(6)
                                                                        .bg(ACCENT_DARK)
                                                                        .children(|ui| {
                                                                            ui.text("默认")
                                                                                .text_size(12)
                                                                                .text_color(ACCENT);
                                                                        });
                                                                }
                                                                ui.row()
                                                                    .px(9)
                                                                    .py(3)
                                                                    .rounded_full()
                                                                    .items_center()
                                                                    .bg(if channel.enabled {
                                                                        GREEN_BG
                                                                    } else {
                                                                        MUTED
                                                                    })
                                                                    .children(|ui| {
                                                                        ui.text(if channel.enabled {
                                                                            "已启用"
                                                                        } else {
                                                                            "未启用"
                                                                        })
                                                                        .text_size(12)
                                                                        .text_color(
                                                                            if channel.enabled {
                                                                                GREEN
                                                                            } else {
                                                                                SUBTEXT
                                                                            },
                                                                        );
                                                                    });
                                                            });
                                                        settings_divider(ui);
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(9)
                                                            .items_center()
                                                            .gap(12)
                                                            .children(|ui| {
                                                                ui.text("接口地址")
                                                                    .text_size(14)
                                                                    .text_color(TEXT)
                                                                    .w(64);
                                                                endpoint_changed =
                                                                    ui.with_theme(control_theme, |ui| {
                                                                        ui.text_input(&mut endpoint)
                                                                            .placeholder("接口地址")
                                                                            .w_fill()
                                                                            .changed()
                                                                    });
                                                            });
                                                        settings_divider(ui);
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(11)
                                                            .items_start()
                                                            .gap(12)
                                                            .children(|ui| {
                                                                ui.column().w_fill().pt(6).gap(8).children(|ui| {
                                                                    ui.text("模型列表")
                                                                        .text_size(14)
                                                                        .text_color(TEXT);
                                                                    ui.text("可配置多个模型，移除已保存模型需二次确认")
                                                                        .text_size(12)
                                                                        .text_color(SUBTEXT.alpha(0.7));
                                                                });
                                                                model_edit = settings_model_editor(
                                                                    ui,
                                                                    &mut models,
                                                                    &mut model_candidates,
                                                                    &mut model_input,
                                                                    ModelEditorConfig {
                                                                        id_prefix: &id_prefix,
                                                                        fetch_aria_label: &fetch_aria,
                                                                        control_theme,
                                                                        btn_theme,
                                                                        show_fetch: is_openai,
                                                                        protect_last: true,
                                                                        fetch_busy: model_fetch_busy,
                                                                        this_fetch_busy,
                                                                    },
                                                                );
                                                                card_model_fetch = model_edit.fetch_requested;
                                                            });
                                                        settings_divider(ui);
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(10)
                                                            .items_center()
                                                            .gap(12)
                                                            .children(|ui| {
                                                                ui.column().w_fill().gap(8).children(|ui| {
                                                                    ui.text("默认模型")
                                                                        .text_size(14)
                                                                        .text_color(TEXT);
                                                                    ui.text("未临时切换时使用该模型")
                                                                        .text_size(12)
                                                                        .text_color(SUBTEXT.alpha(0.7));
                                                                });
                                                                if ui.with_theme(control_theme, |ui| {
                                                                    ui.select(
                                                                        &mut default_card_model,
                                                                        &default_card_model_options,
                                                                    )
                                                                    .w(SETTINGS_CONTROL_WIDTH)
                                                                    .changed()
                                                                }) {
                                                                    default_card_model_changed = true;
                                                                }
                                                            });
                                                        settings_divider(ui);
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(11)
                                                            .items_center()
                                                            .gap(12)
                                                            .children(|ui| {
                                                                ui.column().w_fill().gap(8).children(|ui| {
                                                                    ui.text("支持粒度")
                                                                        .text_size(14)
                                                                        .text_color(TEXT);
                                                                    ui.text("参数面板动态显示勾选的粒度")
                                                                        .text_size(12)
                                                                        .text_color(SUBTEXT.alpha(0.7));
                                                                });
                                                                card_granularity_click =
                                                                    settings_granularity_chips(
                                                                        ui,
                                                                        &channel.supported_granularities(),
                                                                    );
                                                            });
                                                        settings_divider(ui);
                                                        ui.row()
                                                            .w_fill()
                                                            .px(14)
                                                            .py(11)
                                                            .items_center()
                                                            .gap(8)
                                                            .children(|ui| {
                                                                let status_text = if this_fetch_busy {
                                                                    "正在获取模型…".to_string()
                                                                } else if busy {
                                                                    "正在测试连接…".to_string()
                                                                } else {
                                                                    card_notice.clone().unwrap_or_else(|| {
                                                                        "密钥仅保存在系统凭据管理器中".into()
                                                                    })
                                                                };
                                                                let status_color = if this_fetch_busy || busy {
                                                                    ACCENT
                                                                } else if card_notice.is_some() {
                                                                    settings_notice_color(&status_text)
                                                                } else {
                                                                    SUBTEXT
                                                                };
                                                                ui.text(status_text)
                                                                    .text_size(13)
                                                                    .text_color(status_color)
                                                                    .line_clamp(1)
                                                                    .w_fill();
                                                                if ui.with_theme(btn_theme, |ui| {
                                                                    ui.button("测试连接")
                                                                        .icon(IconName::Link)
                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                        .small()
                                                                        .disabled(busy)
                                                                        .clicked()
                                                                }) {
                                                                    test_connection = true;
                                                                }
                                                                if !is_default
                                                                    && ui.with_theme(btn_theme, |ui| {
                                                                        ui.button("设为默认")
                                                                            .variant(
                                                                                cpui::ButtonVariant::Secondary,
                                                                            )
                                                                            .small()
                                                                            .clicked()
                                                                    })
                                                                {
                                                                    default_interface =
                                                                        Some(channel.name.clone());
                                                                }
                                                                if ui.with_theme(btn_theme, |ui| {
                                                                    ui.button("设置密钥")
                                                                        .icon(IconName::Key)
                                                                        .primary()
                                                                        .small()
                                                                        .clicked()
                                                                }) {
                                                                    open_key_dialog = true;
                                                                }
                                                                if ui.with_theme(delete_theme, |ui| {
                                                                    ui.button("删除")
                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                        .small()
                                                                        .clicked()
                                                                }) {
                                                                    remove_interface_id = Some(channel.id.clone());
                                                                }
                                                            });
                                                    });

                                                if endpoint_changed {
                                                    self.store.state.channels[index].base_url = endpoint;
                                                    self.store.persist();
                                                }
                                                if let Some(removed) = model_edit.removed.first() {
                                                    self.request_delete(DeleteTarget::ChannelModel {
                                                        channel_id: channel_id.clone(),
                                                        model: removed.clone(),
                                                    });
                                                }
                                                for added in model_edit.added {
                                                    self.add_channel_model(&channel_id, &added);
                                                }
                                                if model_edit.add_requested
                                                    && self.add_channel_model(&channel_id, &model_input)
                                                {
                                                    model_input.clear();
                                                }
                                                self.channel_model_inputs
                                                    .insert(channel_id.clone(), model_input);
                                                if default_card_model_changed {
                                                    let channel = &mut self.store.state.channels[index];
                                                    if channel.contains_model(&default_card_model) {
                                                        channel.model = default_card_model;
                                                        if self.channel == channel.name {
                                                            self.model = channel.model.clone();
                                                        }
                                                        self.save();
                                                    }
                                                }
                                                if let Some(target) = card_granularity_click {
                                                    let mut next = self.store.state.channels[index]
                                                        .supported_granularities();
                                                    toggle_granularity_in_list(&mut next, &target);
                                                    self.store.state.channels[index].granularities = next;
                                                    self.normalize_resolution_for_channel();
                                                    self.save();
                                                }
                                                if open_key_dialog {
                                                    self.key_channel_id = channel.id.clone();
                                                    self.key_value =
                                                        CredentialStore::get(&self.key_channel_id)
                                                            .unwrap_or_default();
                                                    self.key_notice = None;
                                                    self.show_key_dialog = true;
                                                }
                                                if test_connection && !self.connection_busy {
                                                    self.start_connection_test(channel.clone());
                                                }
                                                if card_model_fetch && !self.model_fetch_busy {
                                                    self.start_channel_model_fetch(&channel);
                                                }
                                            }
                                        });
                                    });

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "安全");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(SURFACE)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(14)
                                                    .items_center()
                                                    .gap(10)
                                                    .children(|ui| {
                                                        ui.icon(IconName::Shield)
                                                            .size(18)
                                                            .text_color(GREEN);
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("密钥安全")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("API Key 只写入系统凭据管理器，不会进入 JSON、SQLite 或项目导出包。")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                    });
                                            });
                                    });
                                }
                                _ => {}
                            }
                        );
                    });
                });
            });

        if self.settings_section != section_before {
            self.settings_notice = None;
        }
        if let Some(target) = new_interface_granularity_click {
            toggle_granularity_in_list(&mut self.interface_granularities, &target);
        }
        if add_interface {
            self.add_interface_from_form();
        }
        if let Some(name) = default_interface {
            self.channel = name;
            self.normalize_model_for_channel();
            self.normalize_resolution_for_channel();
            self.save();
        }
        if let Some(id) = remove_interface_id {
            self.request_delete(DeleteTarget::Channel(id));
        }
        if let Some((is_img2img, value)) = storage_apply {
            self.apply_storage_dir_input(is_img2img, &value);
        }
        if let Some(is_img2img) = storage_pick {
            let current = if is_img2img {
                self.image_to_image_storage_dir()
            } else {
                self.text_to_image_storage_dir()
            };
            let start_dir = if current.is_dir() {
                current
            } else {
                default_download_dir()
            };
            ui.show_file_dialog(
                if is_img2img {
                    "storage-i2i-folder"
                } else {
                    "storage-t2i-folder"
                },
                FileDialog::open_folder()
                    .title(if is_img2img {
                        "选择图生图保存目录"
                    } else {
                        "选择文生图保存目录"
                    })
                    .directory(start_dir),
            );
        }
    }

    /// 打开独立设置窗口；若已打开（或最小化）CPUI 会将其前置并取消最小化，不会重复创建窗口。
    pub(crate) fn open_settings_window(&mut self, ui: &mut Ui<'_>) {
        ui.open_window(settings_window_id(), settings_window_options());
        self.show_settings = true;
    }

    /// 独立原生设置窗口的完整内容（在 `ui.window() == settings_window_id()` 时调用）。
    pub(crate) fn draw_settings_window(&mut self, ui: &mut Ui<'_>) {
        self.poll_connection();
        self.poll_model_fetch();
        if self.poll_updates(ui.waker()) {
            ui.request_repaint_after(Duration::from_millis(250));
        }
        if self.connection_busy || self.model_fetch_busy {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(settings_window_id());
            ui.close_window();
            return;
        }
        self.poll_storage_folder_dialogs(ui);
        self.draw_settings(ui);
    }

    pub(crate) fn poll_storage_folder_dialogs(&mut self, ui: &mut Ui<'_>) {
        use cpui::FileDialogOutcome;
        for (key, is_img2img) in [("storage-t2i-folder", false), ("storage-i2i-folder", true)] {
            match ui.file_dialog_outcome(key) {
                Some(FileDialogOutcome::Chosen([path])) => {
                    self.apply_storage_dir_input(is_img2img, &path.to_string_lossy());
                }
                Some(FileDialogOutcome::Unavailable) => {
                    self.settings_notice =
                        Some("打开系统文件夹选择窗口失败，请直接输入路径后按回车".into());
                }
                _ => {}
            }
        }
    }
}
