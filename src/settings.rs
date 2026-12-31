pub(crate) mod data;
pub(crate) mod interface_form;
pub(crate) mod key_dialog;
pub(crate) mod widgets;

use cpui::Color;
use cpui::FileDialog;
use cpui::IconName;
use cpui::Key;
use cpui::Theme;
use cpui::Ui;
use std::time::Duration;

use crate::app::config::APPEARANCE_OPTIONS;
use crate::app::config::MAX_CONCURRENCY;
use crate::app::config::MIN_CONCURRENCY;
use crate::app::delete::DeleteTarget;
use crate::app::state::Workbench;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::settings_window_options;
use crate::settings::widgets::StorageEditorConfig;
use crate::settings::widgets::settings_storage_editor;
use crate::storage::credentials::CredentialStore;
use crate::storage::paths::default_download_dir;
use crate::storage::paths::default_layer_split_dir;
use crate::theme::c;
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
        c().warning
    } else if note.contains("正在") {
        c().accent
    } else {
        c().green
    }
}

/// 组标题行：高 28（含与分组的间距）、13px 淡色字，左缘与分组卡片左缘对齐。
pub(crate) fn settings_group_heading(ui: &mut Ui<'_>, title: &str) {
    ui.row().w_fill().h(28).items_center().children(|ui| {
        ui.text(title).text_size(13).text_color(c().subtext);
    });
}

/// 组内分隔线：1px 细线，左右各内缩 14（与行内文字左缘对齐）。
pub(crate) fn settings_divider(ui: &mut Ui<'_>) {
    ui.column().w_fill().h(1).mx(14).bg(c().divider);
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
        // 「存储」「外观」已合并为「通用」：旧会话/旧持久化值统一迁移到通用页。
        if matches!(self.settings_section.as_str(), "存储" | "外观") {
            self.settings_section = "通用".into();
        }
        if self.settings_section == "通道"
            || !matches!(
                self.settings_section.as_str(),
                "接口" | "通用" | "数据" | "关于"
            )
        {
            self.settings_section = "接口".into();
        }
        let control_theme = settings_control_theme(ui.theme());
        let mut nav_theme = ui.theme();
        nav_theme.row_height = 36.0;
        nav_theme.radius_sm = 8.0;
        nav_theme.muted = c().muted;
        nav_theme.foreground = c().text;
        nav_theme.muted_foreground = c().subtext;
        nav_theme.font_size = 15.0;
        let query = self.settings_query.trim().to_lowercase();
        let sections = [
            (
                "接口",
                "接口 通道 模型 多模型 获取模型 gpt-image 协议 密钥 api 地址 供应商 默认 接口地址 粒度 清晰度 分辨率 1K 2K 4K 8K",
                IconName::Server,
            ),
            (
                "通用",
                "通用 生图 并发 并发上限 存储 保存 下载 位置 路径 目录 文生图 图生图 智能分层 默认文件夹 downloads storage 外观 主题 浅色 深色 跟随系统 语言 中文 界面 交互 偏好",
                IconName::Settings,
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

        let mut storage_apply: Option<(bool, String)> = None;
        let mut storage_pick: Option<bool> = None;
        let mut layer_split_dir_apply: Option<String> = None;
        let mut layer_split_dir_pick = false;
        let mut concurrency_action: Option<usize> = None;
        let mut appearance_action: Option<String> = None;

        ui.column().w_fill().h_fill().gap(0).bg(c().bg).children(|ui| {
                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    ui.column()
                        .w(210)
                        .h_fill()
                        .gap(0)
                        .bg(c().surface)
                        .children(|ui| {
                            if cfg!(target_os = "macos") {
                                // 顶部留给系统原生红绿灯，可拖动窗口、双击缩放（CPUI integrated_title_bar）。
                                let bar_h = ui.title_bar_insets().height.max(32.0);
                                ui.row()
                                    .w_fill()
                                    .h(bar_h)
                                    .bg(c().surface)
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
                                                .text_color(c().subtext);
                                        });
                                    }
                                    ui.spacer();
                                    ui.column().w_fill().px(8).pt(16).gap(4).children(|ui| {
                                        ui.text("LUMEN")
                                            .text_size(13)
                                            .font_semibold()
                                            .text_color(c().accent);
                                        ui.text("本地优先的 AI 生图工作台")
                                            .text_size(13)
                                            .text_color(c().subtext);
                                    });
                                });
                        });

                    ui.column().w_fill().h_fill().gap(0).bg(c().bg).children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(56)
                            .pl(20)
                            .pr(14)
                            .items_center()
                            .gap(8)
                            .drag_window()
                            .children(|ui| {
                                ui.text("设置").text_size(15).text_color(c().subtext);
                                ui.icon(IconName::ChevronRight)
                                    .size(14)
                                    .text_color(c().subtext);
                                ui.text(self.settings_section.as_str())
                                    .font_semibold()
                                    .text_size(15)
                                    .text_color(c().text);
                            });
                        ui.scroll()
                            .w_fill()
                            .h_fill()
                            .px(20)
                            .pt(4)
                            .pb(24)
                            .gap(16)
                            .children(|ui| match self.settings_section.as_str() {
                                "通用" => {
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
                                    let layer_split_default = default_layer_split_dir();
                                    let layer_split_default_display =
                                        layer_split_default.to_string_lossy().into_owned();
                                    let layer_split_dirty = self.layer_split_dir_input.trim()
                                        != self
                                            .layer_split_storage_dir()
                                            .to_string_lossy()
                                            .as_ref();
                                    let concurrency_now = self.generation_concurrency_limit();
                                    let channel_concurrency = self
                                        .selected_channel_config()
                                        .map(|channel| channel.max_concurrency());
                                    let concurrency_hint = match channel_concurrency {
                                        Some(limit) => format!(
                                            "当前接口最多 {limit} 并发，本批实际最多 {} 个请求同时进行。",
                                            concurrency_now.min(limit)
                                        ),
                                        None => "当前未选择接口；实际并发取本上限与接口最大并发的较小值。"
                                            .to_string(),
                                    };
                                    let concurrency_choices: Vec<(String, String)> =
                                        (MIN_CONCURRENCY..=MAX_CONCURRENCY)
                                            .map(|value| (value.to_string(), format!("{value} 个")))
                                            .collect();
                                    let mut concurrency_value = concurrency_now.to_string();
                                    let appearance_choices: Vec<(String, String)> =
                                        APPEARANCE_OPTIONS
                                            .iter()
                                            .map(|(key, label)| {
                                                ((*key).to_string(), (*label).to_string())
                                            })
                                            .collect();
                                    let mut appearance_value = self.appearance.clone();

                                    // 生图：全局并发上限
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "生图");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(c().surface)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("生图并发上限")
                                                                .text_size(15)
                                                                .text_color(c().text);
                                                            ui.text(format!(
                                                                "同时进行的生图请求数上限（1–10）。{concurrency_hint}"
                                                            ))
                                                            .text_size(13)
                                                            .text_color(c().subtext.alpha(0.7))
                                                            .line_clamp(2);
                                                        });
                                                        if ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut concurrency_value,
                                                                &concurrency_choices,
                                                            )
                                                            .aria_label("生图并发上限选择")
                                                            .w(132)
                                                            .changed()
                                                        }) && let Ok(value) =
                                                            concurrency_value.parse::<usize>()
                                                        {
                                                            concurrency_action = Some(value);
                                                        }
                                                    });
                                            });
                                    });

                                    // 默认保存位置
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "默认保存位置");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(c().surface)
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
                                                                .text_color(c().text);
                                                            ui.text("文字生成图片的保存目录，默认保存到系统下载目录")
                                                                .text_size(13)
                                                                .text_color(c().subtext.alpha(0.7));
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
                                                                .text_color(c().text);
                                                            ui.text(
                                                                "图生图与局部重绘结果保存目录，默认为下载目录",
                                                            )
                                                            .text_size(13)
                                                            .text_color(c().subtext.alpha(0.7));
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
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("智能分层保存位置")
                                                                .text_size(15)
                                                                .text_color(c().text);
                                                            ui.text(
                                                                "智能分层任务的原图与各图层保存目录，默认保存到下载目录下的「Lumen 智能分层」",
                                                            )
                                                            .text_size(13)
                                                            .text_color(c().subtext.alpha(0.7));
                                                        });
                                                        let result = settings_storage_editor(
                                                            ui,
                                                            &mut self.layer_split_dir_input,
                                                            StorageEditorConfig {
                                                                aria_prefix: "智能分层存储位置",
                                                                placeholder: &layer_split_default_display,
                                                                control_theme,
                                                                btn_theme,
                                                                dirty: layer_split_dirty,
                                                            },
                                                        );
                                                        if let Some(value) = result.apply_value {
                                                            layer_split_dir_apply = Some(value);
                                                        }
                                                        if result.pick_requested {
                                                            layer_split_dir_pick = true;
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
                                            .text_color(c().subtext.alpha(0.7))
                                            .line_clamp(2);
                                        }
                                    });

                                    // 界面：外观三态（浅色 / 深色 / 跟随系统）与交互提示
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "界面");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(c().surface)
                                            .children(|ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .h(56)
                                                    .px(14)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("界面主题")
                                                                .text_size(15)
                                                                .text_color(c().text);
                                                            ui.text("浅色、深色，或跟随系统外观自动切换")
                                                                .text_size(13)
                                                                .text_color(c().subtext.alpha(0.7));
                                                        });
                                                        if ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut appearance_value,
                                                                &appearance_choices,
                                                            )
                                                            .aria_label("界面主题选择")
                                                            .w(160)
                                                            .changed()
                                                        }) {
                                                            appearance_action =
                                                                Some(appearance_value.clone());
                                                        }
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .h(48)
                                                    .px(14)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.text("界面语言")
                                                            .text_size(15)
                                                            .text_color(c().text);
                                                        ui.spacer();
                                                        ui.text("简体中文")
                                                            .text_size(14)
                                                            .text_color(c().subtext);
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
                                                                .text_color(c().text);
                                                            ui.text(
                                                                "画布拖动、生成状态和本地保存提示会在工作区内显示。",
                                                            )
                                                            .text_size(13)
                                                            .text_color(c().subtext);
                                                        });
                                                    });
                                            });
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
                                            .bg(c().surface)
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
                                                                .text_color(c().text);
                                                            ui.text(
                                                                "SQLite、生成图片、参考图和提示词模板都保存在本机。",
                                                            )
                                                            .text_size(13)
                                                            .text_color(c().subtext);
                                                        });
                                                        ui.text(&root_display)
                                                            .text_size(13)
                                                            .text_color(c().subtext)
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
                                            .bg(c().surface)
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
                                                                .text_color(c().text);
                                                            ui.text("包含本地状态和 SQLite 记录，不包含系统凭据管理器中的 API Key。")
                                                                .text_size(13)
                                                                .text_color(c().subtext);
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
                                                                .text_color(c().text);
                                                            if let Some(note) = &notice {
                                                                ui.text(note.as_str())
                                                                    .text_size(13)
                                                                    .text_color(settings_notice_color(
                                                                        note,
                                                                    ));
                                                            } else {
                                                                ui.text("从最近一次本地备份恢复应用状态与资料库记录。")
                                                                    .text_size(13)
                                                                    .text_color(c().subtext);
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
                                        .bg(c().surface)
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
                                                        .text_color(c().text);
                                                    ui.text(format!(
                                                        "版本 {} · 本地优先的 AI 生图工作台",
                                                        env!("CARGO_PKG_VERSION")
                                                    ))
                                                    .text_size(14)
                                                    .text_color(c().subtext);
                                                });
                                        });
                                    self.draw_software_update_card(ui);
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        settings_group_heading(ui, "关于 Lumen");
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(c().surface)
                                            .children(|ui| {
                                                for (label, value, color) in [
                                                    ("版本", env!("CARGO_PKG_VERSION").to_string(), c().subtext),
                                                    ("UI 框架", "CPUI 0.2.0".to_string(), c().subtext),
                                                    ("数据策略", "本地保存".to_string(), c().green),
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
                                                            ui.text(label).text_size(15).text_color(c().text);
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
                                            .text_color(c().subtext);
                                    });
                                }
                                "接口" => {
                                    self.normalize_model_for_channel();
                                    let btn_theme = settings_button_theme(ui.theme());
                                    let mut delete_theme = btn_theme;
                                    delete_theme.secondary_foreground = c().danger;
                                    let notice = self.settings_notice.clone();
                                    let busy = self.connection_busy;
                                    let channels = self.store.state.channels.clone();
                                    let channel_count = channels.len();
                                    let mut add_interface_clicked = false;

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        ui.row()
                                            .w_fill()
                                            .h(36)
                                            .items_center()
                                            .children(|ui| {
                                                ui.text(format!("接口列表（{channel_count}）"))
                                                    .text_size(13)
                                                    .text_color(c().subtext);
                                                ui.spacer();
                                                if ui.with_theme(btn_theme, |ui| {
                                                    ui.button("添加接口")
                                                        .icon(IconName::Plus)
                                                        .primary()
                                                        .small()
                                                        .clicked()
                                                }) {
                                                    add_interface_clicked = true;
                                                }
                                            });
                                    });
                                    if add_interface_clicked {
                                        self.open_interface_form(None);
                                    }

                                    ui.column().w_fill().gap(0).children(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .gap(0)
                                            .rounded(12)
                                            .bg(c().surface)
                                            .children(|ui| {
                                                if channels.is_empty() {
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(20)
                                                        .items_center()
                                                        .gap(10)
                                                        .children(|ui| {
                                                            ui.icon(IconName::Server)
                                                                .size(18)
                                                                .text_color(c().subtext);
                                                            ui.text("还没有接口，点击上方「添加接口」创建第一个接口。")
                                                                .text_size(14)
                                                                .text_color(c().subtext);
                                                        });
                                                }
                                                for (index, channel) in channels.iter().enumerate() {
                                                    if index > 0 {
                                                        settings_divider(ui);
                                                    }
                                                    let channel_id = channel.id.clone();
                                                    let is_default = self.channel == channel.name;
                                                    let models = channel.available_models();
                                                    let model_summary = if models.len() > 1 {
                                                        format!(
                                                            "{} 个模型 · 默认 {}",
                                                            models.len(),
                                                            channel.default_model()
                                                        )
                                                    } else {
                                                        format!("模型 {}", channel.default_model())
                                                    };
                                                    let granularity_summary =
                                                        channel.supported_granularities().join(" / ");
                                                    let concurrency_summary =
                                                        channel.max_concurrency();
                                                    let card_notice = notice
                                                        .as_ref()
                                                        .filter(|note| note.contains(&channel.name))
                                                        .cloned();
                                                    let mut edit_clicked = false;
                                                    let mut key_clicked = false;
                                                    let mut test_clicked = false;
                                                    let mut default_clicked = false;
                                                    let mut delete_clicked = false;

                                                    ui.column()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(12)
                                                        .gap(8)
                                                        .children(|ui| {
                                                            ui.row()
                                                                .w_fill()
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
                                                                                .text_color(c().text)
                                                                                .truncate()
                                                                                .w_fill();
                                                                            ui.text(format!(
                                                                                "{} · {}",
                                                                                channel.kind,
                                                                                channel.base_url
                                                                            ))
                                                                            .text_size(12)
                                                                            .text_color(
                                                                                c().subtext
                                                                                    .alpha(0.85),
                                                                            )
                                                                            .truncate()
                                                                            .w_fill();
                                                                            ui.text(format!(
                                                                                "{model_summary} · 粒度 {granularity_summary} · 最大并发 {concurrency_summary}"
                                                                            ))
                                                                            .text_size(12)
                                                                            .text_color(
                                                                                c().subtext
                                                                                    .alpha(0.7),
                                                                            )
                                                                            .truncate()
                                                                            .w_fill();
                                                                        });
                                                                    if is_default {
                                                                        ui.row()
                                                                            .px(9)
                                                                            .py(3)
                                                                            .rounded(6)
                                                                            .bg(c().accent_dark)
                                                                            .children(|ui| {
                                                                                ui.text("默认")
                                                                                    .text_size(12)
                                                                                    .text_color(c().accent);
                                                                            });
                                                                    }
                                                                    ui.row()
                                                                        .px(9)
                                                                        .py(3)
                                                                        .rounded_full()
                                                                        .items_center()
                                                                        .bg(if channel.enabled {
                                                                            c().green_bg
                                                                        } else {
                                                                            c().muted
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
                                                                                    c().green
                                                                                } else {
                                                                                    c().subtext
                                                                                },
                                                                            );
                                                                        });
                                                                    ui.row()
                                                                        .items_center()
                                                                        .gap(8)
                                                                        .children(|ui| {
                                                                            if !is_default
                                                                                && ui.with_theme(
                                                                                    btn_theme,
                                                                                    |ui| {
                                                                                        ui.button("设为默认")
                                                                                            .variant(cpui::ButtonVariant::Secondary)
                                                                                            .small()
                                                                                            .clicked()
                                                                                    },
                                                                                )
                                                                            {
                                                                                default_clicked = true;
                                                                            }
                                                                            if ui.with_theme(
                                                                                btn_theme,
                                                                                |ui| {
                                                                                    ui.button("测试连接")
                                                                                        .icon(IconName::Link)
                                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                                        .small()
                                                                                        .disabled(busy)
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                test_clicked = true;
                                                                            }
                                                                            if ui.with_theme(
                                                                                btn_theme,
                                                                                |ui| {
                                                                                    ui.button("编辑")
                                                                                        .icon(IconName::Edit)
                                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                                        .small()
                                                                                        .aria_label(format!("编辑接口 {}", channel.name))
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                edit_clicked = true;
                                                                            }
                                                                            if ui.with_theme(
                                                                                btn_theme,
                                                                                |ui| {
                                                                                    ui.button("设置密钥")
                                                                                        .icon(IconName::Key)
                                                                                        .icon_only()
                                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                                        .small()
                                                                                        .tooltip("设置密钥")
                                                                                        .aria_label(format!("设置密钥 {}", channel.name))
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                key_clicked = true;
                                                                            }
                                                                            if ui.with_theme(
                                                                                delete_theme,
                                                                                |ui| {
                                                                                    ui.button("删除")
                                                                                        .variant(cpui::ButtonVariant::Secondary)
                                                                                        .small()
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                delete_clicked = true;
                                                                            }
                                                                        });
                                                                });
                                                            if let Some(note) = &card_notice {
                                                                let status_color = if busy {
                                                                    c().accent
                                                                } else {
                                                                    settings_notice_color(note)
                                                                };
                                                                ui.text(note.as_str())
                                                                    .text_size(12)
                                                                    .text_color(status_color)
                                                                    .line_clamp(1)
                                                                    .w_fill();
                                                            }
                                                        });

                                                    if edit_clicked {
                                                        self.open_interface_form(Some(&channel_id));
                                                    }
                                                    if key_clicked {
                                                        self.key_channel_id = channel_id.clone();
                                                        self.key_value =
                                                            CredentialStore::get(&self.key_channel_id)
                                                                .unwrap_or_default();
                                                        self.key_notice = None;
                                                        self.show_key_dialog = true;
                                                    }
                                                    if test_clicked && !self.connection_busy {
                                                        self.start_connection_test(channel.clone());
                                                    }
                                                    if default_clicked {
                                                        self.channel = channel.name.clone();
                                                        self.normalize_model_for_channel();
                                                        self.normalize_resolution_for_channel();
                                                        self.save();
                                                    }
                                                    if delete_clicked {
                                                        self.request_delete(DeleteTarget::Channel(
                                                            channel_id.clone(),
                                                        ));
                                                    }
                                                }
                                            });
                                    });

                                    let notice_matched = notice.as_ref().is_some_and(|note| {
                                        channels.iter().any(|c| note.contains(&c.name))
                                    });
                                    ui.row()
                                        .w_fill()
                                        .px(4)
                                        .pt(10)
                                        .items_center()
                                        .gap(8)
                                        .children(|ui| {
                                            if let Some(note) =
                                                notice.as_ref().filter(|_| !notice_matched)
                                            {
                                                ui.text(note.as_str())
                                                    .text_size(13)
                                                    .text_color(settings_notice_color(note))
                                                    .line_clamp(2)
                                                    .w_fill();
                                            } else {
                                                ui.icon(IconName::Shield)
                                                    .size(14)
                                                    .text_color(c().green);
                                                ui.text("API Key 只写入系统凭据管理器，不会进入 JSON、SQLite 或项目导出包。")
                                                    .text_size(12)
                                                    .text_color(c().subtext.alpha(0.7))
                                                    .w_fill()
                                                    .line_clamp(2);
                                            }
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
        if let Some(value) = concurrency_action {
            self.set_generation_concurrency(value);
        }
        if let Some(key) = appearance_action {
            self.set_appearance_key(&key);
            // 立即让 CPUI 切换外观（全部窗口同帧生效），调色板随下一帧主题同步。
            ui.set_appearance(self.appearance_option());
            crate::theme::set_dark(ui.theme().is_dark());
        }
        if let Some((is_img2img, value)) = storage_apply {
            self.apply_storage_dir_input(is_img2img, &value);
        }
        if let Some(value) = layer_split_dir_apply {
            self.apply_layer_split_dir_input(&value);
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
        if layer_split_dir_pick {
            let current = self.layer_split_storage_dir();
            let start_dir = if current.is_dir() {
                current
            } else {
                default_layer_split_dir()
            };
            ui.show_file_dialog(
                "storage-layersplit-folder",
                FileDialog::open_folder()
                    .title("选择智能分层保存目录")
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
        match ui.file_dialog_outcome("storage-layersplit-folder") {
            Some(FileDialogOutcome::Chosen([path])) => {
                self.apply_layer_split_dir_input(&path.to_string_lossy());
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.settings_notice =
                    Some("打开系统文件夹选择窗口失败，请直接输入路径后按回车".into());
            }
            _ => {}
        }
    }
}
