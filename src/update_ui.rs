pub(crate) mod window;

use cpui::Color;

use crate::app::state::Workbench;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::update_dialog_window_id;
use crate::theme::ACCENT;
use crate::theme::GREEN;
use crate::theme::SUBTEXT;
use crate::theme::WARNING_COLOR;
use crate::updates;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateUiAction {
    Check,
    Install,
    Restart,
    OpenPage,
    None,
}

/// 返回「关于 → 软件更新」右侧主按钮的（动作、是否可用、文案）。
pub(crate) fn update_ui_action(
    state: &updates::UpdateState,
    can_install: bool,
) -> (UpdateUiAction, bool, &'static str) {
    match state {
        updates::UpdateState::Off => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Idle | updates::UpdateState::Latest => {
            (UpdateUiAction::Check, true, "检查更新")
        }
        updates::UpdateState::Checking => (UpdateUiAction::None, false, "正在检查…"),
        updates::UpdateState::Found { .. } if can_install => {
            (UpdateUiAction::Install, true, "立即更新")
        }
        updates::UpdateState::Found { .. } => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Downloading { .. } => (UpdateUiAction::None, false, "正在下载"),
        updates::UpdateState::Ready { .. } if can_install => {
            (UpdateUiAction::Restart, true, "重启并安装")
        }
        updates::UpdateState::Ready { .. } => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Failed(_) => (UpdateUiAction::Check, true, "重试检查"),
        updates::UpdateState::InstallFailed(_) if can_install => {
            (UpdateUiAction::Install, true, "重试安装")
        }
        updates::UpdateState::InstallFailed(_) => (UpdateUiAction::OpenPage, true, "前往下载"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogPrimary {
    Check,
    Install,
    OpenPage,
    Restart,
    Dismiss,
}

pub(crate) fn topbar_update_hint(
    state: &updates::UpdateState,
    skipped_version: &str,
) -> Option<String> {
    match state {
        updates::UpdateState::Found { version, .. } if version != skipped_version => {
            Some(format!("新版本 {version}"))
        }
        updates::UpdateState::Ready { version } => Some(format!("{version} 待重启")),
        updates::UpdateState::Downloading { percent, .. } => Some(format!("下载中 {percent}%")),
        _ => None,
    }
}

pub(crate) struct UpdateDialogView {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) message_color: Color,
    pub(crate) show_spinner: bool,
    pub(crate) percent: Option<u8>,
    pub(crate) primary_label: &'static str,
    pub(crate) primary_action: DialogPrimary,
    pub(crate) secondary_label: Option<&'static str>,
    pub(crate) show_skip: bool,
}

/// 「软件更新」原生系统弹窗的纯视图映射（布局与文案对齐 Winc / Sparkle 更新提示）。
pub(crate) fn update_dialog_view(
    state: &updates::UpdateState,
    can_install: bool,
    current_version: &str,
) -> UpdateDialogView {
    match state {
        updates::UpdateState::Off => UpdateDialogView {
            title: "自动更新未启用".into(),
            message: "当前构建未内置有效更新公钥，可从发布页手动下载新版本。".into(),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: None,
            primary_label: "前往下载",
            primary_action: DialogPrimary::OpenPage,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Idle => UpdateDialogView {
            title: "检查更新".into(),
            message: format!("当前版本 {current_version}，点击下方按钮检查是否有新版本。"),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: None,
            primary_label: "检查更新",
            primary_action: DialogPrimary::Check,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Checking => UpdateDialogView {
            title: "正在检查更新…".into(),
            message: "正在获取已签名的更新清单并校验签名，请稍候。".into(),
            message_color: ACCENT,
            show_spinner: true,
            percent: None,
            primary_label: "后台运行",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Latest => UpdateDialogView {
            title: "已是最新版本".into(),
            message: format!("您当前的 Lumen {current_version} 已是最新版本，无需更新。"),
            message_color: GREEN,
            show_spinner: false,
            percent: None,
            primary_label: "好",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Found { version, .. } => {
            if can_install {
                UpdateDialogView {
                    title: "新版本的 Lumen 已经发布".into(),
                    message: format!(
                        "Lumen {version} 可供下载，您现在的版本是 {current_version}。要现在下载吗？"
                    ),
                    message_color: SUBTEXT,
                    show_spinner: false,
                    percent: None,
                    primary_label: "安装更新",
                    primary_action: DialogPrimary::Install,
                    secondary_label: Some("稍后"),
                    show_skip: true,
                }
            } else {
                UpdateDialogView {
                    title: "新版本的 Lumen 已经发布".into(),
                    message: format!(
                        "Lumen {version} 可供下载，您现在的版本是 {current_version}。当前安装方式需前往发布页下载新版本。"
                    ),
                    message_color: SUBTEXT,
                    show_spinner: false,
                    percent: None,
                    primary_label: "前往下载",
                    primary_action: DialogPrimary::OpenPage,
                    secondary_label: Some("稍后"),
                    show_skip: true,
                }
            }
        }
        updates::UpdateState::Downloading { version, percent } => UpdateDialogView {
            title: format!("正在下载 Lumen {version}…"),
            message: "下载完成后会自动核对文件大小与签名；关闭本窗口可在后台继续下载。".into(),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: Some(*percent),
            primary_label: "后台下载",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Ready { version } => UpdateDialogView {
            title: "新版本已准备就绪".into(),
            message: format!("Lumen {version} 已下载并通过签名校验，重启后立即完成安装。"),
            message_color: GREEN,
            show_spinner: false,
            percent: None,
            primary_label: if can_install {
                "重启并安装"
            } else {
                "前往下载"
            },
            primary_action: if can_install {
                DialogPrimary::Restart
            } else {
                DialogPrimary::OpenPage
            },
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Failed(error) => UpdateDialogView {
            title: "检查更新失败".into(),
            message: error.clone(),
            message_color: WARNING_COLOR,
            show_spinner: false,
            percent: None,
            primary_label: "重试",
            primary_action: DialogPrimary::Check,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::InstallFailed(error) => UpdateDialogView {
            title: "更新安装未完成".into(),
            message: error.clone(),
            message_color: WARNING_COLOR,
            show_spinner: false,
            percent: None,
            primary_label: if can_install {
                "重试安装"
            } else {
                "前往下载"
            },
            primary_action: if can_install {
                DialogPrimary::Install
            } else {
                DialogPrimary::OpenPage
            },
            secondary_label: Some("稍后"),
            show_skip: false,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateWindowCommand {
    Stay,
    Close,
    Quit,
}

impl Workbench {
    pub(crate) fn poll_updates(&mut self, waker: cpui::Waker) -> bool {
        if !self.update_waker_set {
            updates::set_waker(waker);
            self.update_waker_set = true;
        }
        #[cfg(test)]
        if let Some(override_state) = self.update_state_override.clone() {
            self.update_state = override_state;
            return matches!(
                self.update_state,
                updates::UpdateState::Checking | updates::UpdateState::Downloading { .. }
            );
        }
        self.update_state = updates::state();
        matches!(
            self.update_state,
            updates::UpdateState::Checking | updates::UpdateState::Downloading { .. }
        )
    }

    pub(crate) fn open_update_release_page(&mut self) {
        let version = match &self.update_state {
            updates::UpdateState::Found { version, .. } => Some(version.clone()),
            _ => None,
        };
        if let Err(error) = updates::open_release_page(version.as_deref()) {
            self.update_action_error = Some(error);
        }
    }

    pub(crate) fn perform_update_action(&mut self, action: UpdateUiAction) -> bool {
        match action {
            UpdateUiAction::Check => {
                self.update_action_error = None;
                updates::check();
                self.update_state = updates::state();
                self.open_update_dialog(true);
            }
            UpdateUiAction::Install => {
                self.update_action_error = None;
                updates::install();
                self.update_state = updates::state();
                self.open_update_dialog(true);
            }
            UpdateUiAction::Restart => {
                self.update_action_error = None;
                updates::restart();
                self.save();
                return true;
            }
            UpdateUiAction::OpenPage => self.open_update_release_page(),
            UpdateUiAction::None => {}
        }
        false
    }

    pub(crate) fn open_update_dialog(&mut self, from_settings: bool) {
        self.update_dialog_parent = if from_settings {
            settings_window_id()
        } else {
            cpui::Window::MAIN
        };
        self.show_update_dialog = true;
        self.raise_windows.push(update_dialog_window_id());
    }

    pub(crate) fn skip_update_version(&mut self, version: &str) {
        self.store.state.skipped_update_version = version.to_string();
        self.save();
    }

    pub(crate) fn run_update_dialog_primary(
        &mut self,
        action: DialogPrimary,
    ) -> UpdateWindowCommand {
        match action {
            DialogPrimary::Check => {
                self.update_action_error = None;
                updates::check();
                self.update_state = updates::state();
            }
            DialogPrimary::Install => {
                self.update_action_error = None;
                updates::install();
                self.update_state = updates::state();
            }
            DialogPrimary::OpenPage => self.open_update_release_page(),
            DialogPrimary::Restart => {
                self.update_action_error = None;
                updates::restart();
                self.save();
                return UpdateWindowCommand::Quit;
            }
            DialogPrimary::Dismiss => {
                self.close_dialog_tree(update_dialog_window_id());
                return UpdateWindowCommand::Close;
            }
        }
        UpdateWindowCommand::Stay
    }
}
