use cpui::IconName;
use cpui::Key;
use cpui::Ui;
use std::time::Duration;

use crate::app::state::Workbench;
use crate::app::window_spec::update_dialog_window_id;
use crate::settings::settings_divider;
use crate::settings::settings_group_heading;
use crate::theme::c;
use crate::theme::dialog_button_theme;
use crate::theme::settings_button_theme;
use crate::update_ui::DialogPrimary;
use crate::update_ui::UpdateUiAction;
use crate::update_ui::UpdateWindowCommand;
use crate::update_ui::update_dialog_view;
use crate::update_ui::update_ui_action;
use crate::updates;

impl Workbench {
    pub(crate) fn draw_software_update_card(&mut self, ui: &mut Ui<'_>) {
        let btn_theme = settings_button_theme(ui.theme());
        let state = self.update_state.clone();
        let can_install = updates::can_install();
        let hint = updates::delivery_hint();
        let action_error = self.update_action_error.clone();
        let current_version = updates::CURRENT_VERSION.to_string();

        let (headline, subline, status_color, notes_preview, download_percent) = match &state {
            updates::UpdateState::Off => (
                "自动更新未启用".to_string(),
                "当前构建未内置有效更新公钥，可从发布页手动下载新版本。".to_string(),
                c().subtext,
                None,
                None,
            ),
            updates::UpdateState::Idle => (
                "尚未检查更新".to_string(),
                format!("当前版本 {current_version} · {hint}"),
                c().subtext,
                None,
                None,
            ),
            updates::UpdateState::Checking => (
                "正在检查更新…".to_string(),
                "正在获取已签名的更新清单并校验签名。".to_string(),
                c().accent,
                None,
                None,
            ),
            updates::UpdateState::Latest => (
                format!("当前已是最新版本（{current_version}）"),
                "没有发现比当前版本更新的发布。".to_string(),
                c().green,
                None,
                None,
            ),
            updates::UpdateState::Found { version, notes } => {
                let preview = notes
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .map(|line| line.chars().take(96).collect::<String>())
                    .filter(|line| !line.is_empty());
                let sub = if can_install {
                    format!("发现新版本 {version}，点击「立即更新」下载并在重启后完成安装。")
                } else {
                    format!("发现新版本 {version}，当前安装方式需前往发布页下载升级。")
                };
                (
                    format!("发现新版本 {version}"),
                    sub,
                    c().accent,
                    preview,
                    None,
                )
            }
            updates::UpdateState::Downloading { version, percent } => (
                format!("正在下载新版本 {version}（{percent}%）"),
                "下载完成后会自动核对文件大小与 Ed25519 签名。".to_string(),
                c().accent,
                None,
                Some(*percent),
            ),
            updates::UpdateState::Ready { version } => (
                format!("新版本 {version} 已准备就绪"),
                "更新包已通过签名校验，重启后立即完成安装。".to_string(),
                c().green,
                None,
                None,
            ),
            updates::UpdateState::Failed(error) => (
                "检查更新失败".to_string(),
                error.clone(),
                c().warning,
                None,
                None,
            ),
            updates::UpdateState::InstallFailed(error) => (
                "更新安装未完成".to_string(),
                error.clone(),
                c().warning,
                None,
                None,
            ),
        };
        let (action, enabled, button_label) = update_ui_action(&state, can_install);

        ui.column().w_fill().gap(0).children(|ui| {
            settings_group_heading(ui, "软件更新");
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
                                ui.text("自动检查更新").text_size(15).text_color(c().text);
                                ui.text(
                                    "启动后 5 秒首检，之后每 24 小时检查一次；只提醒，不自动下载。",
                                )
                                .text_size(13)
                                .text_color(c().subtext);
                            });
                            let mut enabled_switch = self.auto_check_update;
                            if ui.switch(&mut enabled_switch, "").changed() {
                                self.auto_check_update = enabled_switch;
                                updates::set_auto_check(enabled_switch);
                                self.save();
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
                                ui.text(&headline).text_size(15).text_color(c().text);
                                ui.text(&subline).text_size(13).text_color(status_color);
                                if let Some(preview) = &notes_preview {
                                    ui.text(preview).text_size(12).text_color(c().subtext);
                                }
                                if let Some(error) = &action_error {
                                    ui.text(format!("打开链接失败：{error}"))
                                        .text_size(12)
                                        .text_color(c().warning);
                                }
                            });
                            if let Some(percent) = download_percent {
                                ui.column().w(180).gap(6).children(|ui| {
                                    ui.progress(f64::from(percent) / 100.0);
                                    ui.text(format!("{percent}%"))
                                        .text_size(12)
                                        .text_color(c().accent);
                                });
                            }
                            ui.row().gap(8).items_center().children(|ui| {
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("发布页")
                                        .icon(IconName::ArrowUpRight)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .clicked()
                                }) {
                                    self.open_update_release_page();
                                }
                                if action != UpdateUiAction::None
                                    && ui.with_theme(btn_theme, |ui| {
                                        ui.button(button_label)
                                            .icon(match action {
                                                UpdateUiAction::Install => IconName::Download,
                                                UpdateUiAction::Restart => IconName::ArrowUp,
                                                _ => IconName::ArrowUpRight,
                                            })
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .disabled(!enabled)
                                            .clicked()
                                    })
                                    && self.perform_update_action(action)
                                {
                                    ui.quit();
                                }
                            });
                        });
                });
        });
    }

    /// 软件更新原生窗口（对齐 Winc / Sparkle 更新提示样式：图标 + 标题 + 说明 + 跳过/安装按钮），
    /// 检查中、下载进度、下载完成重启安装均在同一窗口内完成状态流转。
    pub(crate) fn draw_update_dialog_window(&mut self, ui: &mut Ui<'_>) {
        if self.poll_updates(ui.waker()) {
            ui.request_repaint_after(Duration::from_millis(250));
        }
        ui.set_title("软件更新");
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }

        let current_version = updates::CURRENT_VERSION;
        let can_install = updates::can_install();
        let view = update_dialog_view(&self.update_state, can_install, current_version);
        let found_version = match &self.update_state {
            updates::UpdateState::Found { version, .. } => Some(version.clone()),
            _ => None,
        };

        let btn_theme = dialog_button_theme(ui.theme());
        let mut close_window = false;
        let mut skip_version: Option<String> = None;
        let mut primary_clicked = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(22)
            .gap(14)
            .bg(c().surface)
            .children(|ui| {
                ui.row().w_fill().gap(16).items_center().children(|ui| {
                    ui.column()
                        .w(72)
                        .h(72)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.image(&self.logo).size(64, 64).alt("Lumen");
                        });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text(&view.title)
                            .font_semibold()
                            .text_size(17)
                            .text_color(c().text)
                            .line_clamp(2);
                        ui.text(&view.message)
                            .text_size(13)
                            .text_color(view.message_color)
                            .line_clamp(3);
                    });
                });

                if view.show_spinner {
                    ui.row()
                        .w_fill()
                        .gap(10)
                        .items_center()
                        .pl(88)
                        .children(|ui| {
                            ui.spinner().size(16);
                            ui.text("正在连接更新服务器…")
                                .text_size(12)
                                .text_color(c().subtext);
                        });
                }
                if let Some(percent) = view.percent {
                    ui.column().w_fill().gap(6).pl(88).children(|ui| {
                        ui.row().w_fill().items_center().gap(10).children(|ui| {
                            ui.progress(f64::from(percent) / 100.0).w_fill();
                            ui.text(format!("{percent}%"))
                                .text_size(12)
                                .text_color(c().accent);
                        });
                    });
                }

                if let Some(error) = self.update_action_error.as_deref() {
                    ui.text(format!("打开发布页失败：{error}"))
                        .text_size(12)
                        .text_color(c().warning)
                        .line_clamp(2);
                }

                ui.spacer();
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    if view.show_skip
                        && ui.with_theme(btn_theme, |ui| {
                            ui.button("跳过这个版本")
                                .variant(cpui::ButtonVariant::Secondary)
                                .clicked()
                        })
                        && let Some(version) = &found_version
                    {
                        skip_version = Some(version.clone());
                    }
                    ui.spacer();
                    if let Some(secondary) = view.secondary_label
                        && ui.with_theme(btn_theme, |ui| {
                            ui.button(secondary)
                                .variant(cpui::ButtonVariant::Secondary)
                                .clicked()
                        })
                    {
                        close_window = true;
                    }
                    let icon = match view.primary_action {
                        DialogPrimary::Check => Some(IconName::Refresh),
                        DialogPrimary::Install => Some(IconName::Download),
                        DialogPrimary::OpenPage => Some(IconName::ArrowUpRight),
                        DialogPrimary::Restart => Some(IconName::ArrowUp),
                        DialogPrimary::Dismiss => None,
                    };
                    let clicked = ui.with_theme(btn_theme, |ui| {
                        let el = ui.button(view.primary_label).primary();
                        let el = match icon {
                            Some(icon) => el.icon(icon),
                            None => el,
                        };
                        el.w(if view.primary_label.len() >= 12 {
                            118
                        } else {
                            96
                        })
                        .clicked()
                    });
                    if clicked {
                        primary_clicked = true;
                    }
                });
            });

        if close_window {
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }
        if let Some(version) = skip_version {
            self.skip_update_version(&version);
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }
        if primary_clicked || ui.key_pressed(Key::Enter) {
            match self.run_update_dialog_primary(view.primary_action) {
                UpdateWindowCommand::Stay => {}
                UpdateWindowCommand::Close => ui.close_window(),
                UpdateWindowCommand::Quit => ui.quit(),
            }
        }
    }
}
