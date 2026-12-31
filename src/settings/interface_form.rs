use cpui::IconName;
use cpui::Key;
use cpui::Ui;
use std::time::Duration;

use crate::app::config::ModelFetchTarget;
use crate::app::config::merge_model_lists;
use crate::app::state::Workbench;
use crate::app::window_spec::interface_form_window_id;
use crate::settings::SETTINGS_CONTROL_WIDTH;
use crate::settings::settings_divider;
use crate::settings::settings_notice_color;
use crate::settings::widgets::ModelEditorConfig;
use crate::settings::widgets::settings_granularity_chips;
use crate::settings::widgets::settings_model_editor;
use crate::settings::widgets::toggle_granularity_in_list;
use crate::theme::c;
use crate::theme::dialog_button_theme;
use crate::theme::settings_button_theme;
use crate::theme::settings_control_theme;

impl Workbench {
    pub(crate) fn draw_interface_form_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_interface_form {
            ui.close_window();
            return;
        }
        if let Some(id) = self.editing_interface_id.as_deref()
            && !self
                .store
                .state
                .channels
                .iter()
                .any(|channel| channel.id == id)
        {
            self.close_dialog_tree(interface_form_window_id());
            ui.close_window();
            return;
        }

        let editing = self.editing_interface_id.is_some();
        ui.set_title(if editing {
            "编辑接口"
        } else {
            "添加接口"
        });

        // 本窗口独立轮询模型拉取结果并调度自身重绘，父设置窗口在后台时也能实时刷新进度。
        self.poll_model_fetch();
        if self.model_fetch_busy {
            ui.request_repaint_after(Duration::from_millis(100));
        }

        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(interface_form_window_id());
            ui.close_window();
            return;
        }

        let control_theme = settings_control_theme(ui.theme());
        let btn_theme = settings_button_theme(ui.theme());
        let footer_btn_theme = dialog_button_theme(ui.theme());

        let model_fetch_busy = self.model_fetch_busy;
        let model_fetch_target = self.model_fetch_target.clone();
        let this_fetch_busy = model_fetch_busy
            && model_fetch_target.as_ref() == Some(&ModelFetchTarget::InterfaceForm);
        let is_openai = self.interface_protocol == "openai_compatible";
        let notice = self.interface_form_notice.clone();
        let protocol_choices = [
            ("openai_compatible".to_string(), "OpenAI 兼容"),
            ("gemini_native".to_string(), "Gemini 原生"),
        ];
        let default_model_options: Vec<(String, String)> =
            merge_model_lists(&self.interface_model_options, &self.interface_models)
                .into_iter()
                .map(|model| (model.clone(), model))
                .collect();
        let mut default_model_value = if default_model_options
            .iter()
            .any(|(v, _)| v == &self.interface_default_model)
        {
            self.interface_default_model.clone()
        } else {
            self.interface_models.first().cloned().unwrap_or_default()
        };

        let mut cancel_requested = false;
        let mut submit_requested = false;
        let mut protocol_changed = false;
        let mut granularity_click: Option<String> = None;
        let mut max_concurrency_changed = false;
        let mut default_model_changed = false;
        let mut add_model_requested = false;
        let mut fetch_models_requested = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(c().surface)
            .children(|ui| {
                ui.scroll()
                    .w_fill()
                    .h_fill()
                    .px(20)
                    .pt(6)
                    .pb(10)
                    .children(|ui| {
                        ui.column().w_fill().gap(0).children(|ui| {
                            // 接口名称
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("接口名称").text_size(15).text_color(c().text);
                                        ui.text("用于在工作台和列表中识别该接口")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75));
                                    });
                                    ui.with_theme(control_theme, |ui| {
                                        let input = ui
                                            .text_input(&mut self.interface_name)
                                            .placeholder("例如：主力生图接口")
                                            .w(SETTINGS_CONTROL_WIDTH)
                                            .aria_label("接口名称输入");
                                        if editing {
                                            input
                                        } else {
                                            input.autofocus()
                                        };
                                    });
                                });
                            settings_divider(ui);

                            // 接口协议
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("接口协议").text_size(15).text_color(c().text);
                                        ui.text("OpenAI Images 兼容或 Gemini 原生协议")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75));
                                    });
                                    protocol_changed = ui.with_theme(control_theme, |ui| {
                                        ui.select(&mut self.interface_protocol, &protocol_choices)
                                            .aria_label("接口协议选择")
                                            .w(SETTINGS_CONTROL_WIDTH)
                                            .changed()
                                    });
                                });
                            settings_divider(ui);

                            // 接口地址
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("接口地址").text_size(15).text_color(c().text);
                                        ui.text("Base URL，例如 https://api.openai.com/v1")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75))
                                            .line_clamp(2);
                                    });
                                    ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.interface_url)
                                            .placeholder("https://api.openai.com/v1")
                                            .w(SETTINGS_CONTROL_WIDTH)
                                            .aria_label("接口地址输入");
                                    });
                                });
                            settings_divider(ui);

                            // API 密钥
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("API 密钥").text_size(15).text_color(c().text);
                                        ui.text(if editing {
                                            "留空则保持原密钥不变；仅写入系统凭据管理器"
                                        } else {
                                            "必填，获取模型时使用；仅写入系统凭据管理器"
                                        })
                                        .text_size(12)
                                        .text_color(c().subtext.alpha(0.75))
                                        .line_clamp(2);
                                    });
                                    ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.interface_key)
                                            .placeholder("sk-...")
                                            .password()
                                            .revealable()
                                            .w(SETTINGS_CONTROL_WIDTH)
                                            .aria_label("接口 API Key 输入");
                                    });
                                });
                            settings_divider(ui);

                            // 支持模型
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_start()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().pt(6).gap(4).children(|ui| {
                                        ui.text("支持模型").text_size(15).text_color(c().text);
                                        ui.text("可下拉多选、手动添加或在线获取")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75))
                                            .line_clamp(2);
                                    });
                                    let edit_result = settings_model_editor(
                                        ui,
                                        &mut self.interface_models,
                                        &mut self.interface_model_options,
                                        &mut self.interface_model,
                                        ModelEditorConfig {
                                            id_prefix: "接口表单",
                                            fetch_aria_label: "获取模型",
                                            control_theme,
                                            btn_theme,
                                            show_fetch: is_openai,
                                            protect_last: true,
                                            fetch_busy: model_fetch_busy,
                                            this_fetch_busy,
                                        },
                                    );
                                    add_model_requested = edit_result.add_requested;
                                    fetch_models_requested = edit_result.fetch_requested;
                                });
                            settings_divider(ui);

                            // 默认模型
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("默认模型").text_size(15).text_color(c().text);
                                        ui.text("当前接口未临时切换模型时使用该模型")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75))
                                            .line_clamp(2);
                                    });
                                    if default_model_options.is_empty() {
                                        ui.text("请先添加模型")
                                            .text_size(13)
                                            .text_color(c().subtext)
                                            .w(SETTINGS_CONTROL_WIDTH);
                                    } else {
                                        default_model_changed =
                                            ui.with_theme(control_theme, |ui| {
                                                ui.select(
                                                    &mut default_model_value,
                                                    &default_model_options,
                                                )
                                                .aria_label("接口默认模型选择")
                                                .w(SETTINGS_CONTROL_WIDTH)
                                                .changed()
                                            });
                                    }
                                });
                            settings_divider(ui);

                            // 支持粒度
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("支持粒度").text_size(15).text_color(c().text);
                                        ui.text("工作台参数面板只显示勾选的清晰度档位")
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75))
                                            .line_clamp(2);
                                    });
                                    granularity_click = settings_granularity_chips(
                                        ui,
                                        &self.interface_granularities,
                                    );
                                });
                            settings_divider(ui);

                            // 最大并发：单个接口同时允许的生图请求数上限
                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text("最大并发").text_size(15).text_color(c().text);
                                        ui.text(
                                            "该接口同时最多允许的生图请求数（1–10），最终并发还受「设置 › 通用 › 生图并发上限」约束",
                                        )
                                        .text_size(12)
                                        .text_color(c().subtext.alpha(0.75))
                                        .line_clamp(2);
                                    });
                                    if ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.interface_max_concurrency)
                                            .placeholder("1–10")
                                            .w(SETTINGS_CONTROL_WIDTH)
                                            .aria_label("接口最大并发输入")
                                            .changed()
                                    }) {
                                        max_concurrency_changed = true;
                                    }
                                });
                            settings_divider(ui);

                            ui.row()
                                .w_fill()
                                .py(10)
                                .items_center()
                                .gap(8)
                                .children(|ui| {
                                    if let Some(note) = &notice {
                                        ui.text(note.as_str())
                                            .text_size(13)
                                            .text_color(settings_notice_color(note))
                                            .line_clamp(2)
                                            .w_fill();
                                    } else {
                                        ui.text("保存后立即生效；取消或按 Esc 不会修改已保存配置")
                                            .text_size(12)
                                            .text_color(c().accent.alpha(0.85))
                                            .w_fill();
                                    }
                                });
                        });
                    });

                ui.column().w_fill().h(1).bg(c().divider);
                ui.row()
                    .w_fill()
                    .h(64)
                    .px(22)
                    .items_center()
                    .justify_end()
                    .gap(10)
                    .bg(c().surface)
                    .children(|ui| {
                        if ui.with_theme(footer_btn_theme, |ui| {
                            ui.button("取消").outline().w(88).clicked()
                        }) {
                            cancel_requested = true;
                        }
                        if ui.with_theme(footer_btn_theme, |ui| {
                            ui.button(if editing {
                                "保存修改"
                            } else {
                                "添加接口"
                            })
                            .icon(IconName::Check)
                            .primary()
                            .w(124)
                            .clicked()
                        }) {
                            submit_requested = true;
                        }
                    });
            });

        if protocol_changed {
            self.on_interface_form_protocol_changed();
        }
        if max_concurrency_changed {
            // 只保留数字，最多两位（上限 10）。
            self.interface_max_concurrency = self
                .interface_max_concurrency
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .take(2)
                .collect();
        }
        if let Some(target) = granularity_click {
            toggle_granularity_in_list(&mut self.interface_granularities, &target);
        }
        if add_model_requested {
            self.add_interface_model_input();
        }
        if default_model_changed
            && default_model_options
                .iter()
                .any(|(v, _)| v == &default_model_value)
        {
            self.interface_default_model = default_model_value;
        }
        if !self
            .interface_models
            .contains(&self.interface_default_model)
        {
            self.interface_default_model =
                self.interface_models.first().cloned().unwrap_or_default();
        }
        if fetch_models_requested {
            self.start_interface_model_fetch();
        }

        if cancel_requested {
            self.close_dialog_tree(interface_form_window_id());
            ui.close_window();
            return;
        }
        if submit_requested && self.submit_interface_form() {
            self.close_dialog_tree(interface_form_window_id());
            ui.close_window();
        }
    }
}
