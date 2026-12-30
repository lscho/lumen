use super::harness::*;
use crate::app::Page;
use crate::app::config::AppState;
use crate::app::state::Workbench;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::update_dialog_window_id;
use crate::storage::store::Store;
use crate::update_ui::DialogPrimary;
use crate::update_ui::UpdateUiAction;
use crate::update_ui::topbar_update_hint;
use crate::update_ui::update_dialog_view;
use crate::update_ui::update_ui_action;
use crate::updates;
use cpui::Key;
use std::fs;
use std::time::Duration;
use uuid::Uuid;

#[test]
fn update_dialog_view_matches_winc_copy_and_button_mapping() {
    let current = updates::CURRENT_VERSION;
    let found = updates::UpdateState::Found {
        version: "0.9.9".into(),
        notes: String::new(),
    };
    let install_view = update_dialog_view(&found, true, current);
    assert_eq!(install_view.title, "新版本的 Lumen 已经发布");
    assert_eq!(
        install_view.message,
        format!("Lumen 0.9.9 可供下载，您现在的版本是 {current}。要现在下载吗？")
    );
    assert_eq!(install_view.primary_label, "安装更新");
    assert_eq!(install_view.primary_action, DialogPrimary::Install);
    assert_eq!(install_view.secondary_label, Some("稍后"));
    assert!(install_view.show_skip);

    let page_view = update_dialog_view(&found, false, current);
    assert_eq!(page_view.primary_label, "前往下载");
    assert_eq!(page_view.primary_action, DialogPrimary::OpenPage);
    assert!(page_view.show_skip);

    let latest = update_dialog_view(&updates::UpdateState::Latest, true, current);
    assert_eq!(latest.primary_label, "好");
    assert_eq!(latest.secondary_label, None);
    assert_eq!(latest.primary_action, DialogPrimary::Dismiss);

    let checking = update_dialog_view(&updates::UpdateState::Checking, true, current);
    assert!(checking.show_spinner);
    assert_eq!(checking.primary_action, DialogPrimary::Dismiss);

    let downloading = update_dialog_view(
        &updates::UpdateState::Downloading {
            version: "0.9.9".into(),
            percent: 42,
        },
        true,
        current,
    );
    assert_eq!(downloading.percent, Some(42));
    assert_eq!(downloading.primary_label, "后台下载");

    let ready = update_dialog_view(
        &updates::UpdateState::Ready {
            version: "0.9.9".into(),
        },
        true,
        current,
    );
    assert_eq!(ready.primary_label, "重启并安装");
    assert_eq!(ready.primary_action, DialogPrimary::Restart);

    let failed = update_dialog_view(
        &updates::UpdateState::Failed("网络错误".into()),
        true,
        current,
    );
    assert_eq!(failed.title, "检查更新失败");
    assert_eq!(failed.message, "网络错误");
    assert_eq!(failed.primary_label, "重试");
    assert_eq!(failed.primary_action, DialogPrimary::Check);

    let install_failed = update_dialog_view(
        &updates::UpdateState::InstallFailed("磁盘不足".into()),
        true,
        current,
    );
    assert_eq!(install_failed.primary_label, "重试安装");
    assert_eq!(install_failed.primary_action, DialogPrimary::Install);

    // 顶栏提醒与跳过版本过滤
    assert_eq!(
        topbar_update_hint(&found, ""),
        Some("新版本 0.9.9".to_string())
    );
    assert_eq!(topbar_update_hint(&found, "0.9.9"), None);
    assert_eq!(
        topbar_update_hint(
            &updates::UpdateState::Ready {
                version: "0.9.9".into()
            },
            "0.9.9"
        ),
        Some("0.9.9 待重启".to_string())
    );
}

#[test]
fn topbar_update_pill_pops_native_update_dialog_and_skip_hides_pill() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let update_win = update_dialog_window_id();
    test.app.page = Page::Studio;
    test.app.update_state_override = Some(updates::UpdateState::Found {
        version: "0.9.9".into(),
        notes: String::new(),
    });
    for _ in 0..3 {
        test.frame();
    }

    assert!(!test.matching_points(main, "新版本 0.9.9").is_empty());
    test.click_label(main, "新版本 0.9.9");
    for _ in 0..3 {
        test.frame();
    }

    assert!(
        test.is_open(update_win),
        "点击顶栏新版本胶囊应弹出软件更新原生窗口"
    );
    assert!(!test.app.show_settings, "不应再跳转打开设置窗口");
    assert!(!test.is_open(settings_window_id()));
    assert_eq!(test.app.dialog_parent(update_win), Some(main));

    assert!(
        !test
            .matching_points(update_win, "新版本的 Lumen 已经发布")
            .is_empty()
    );
    let expected_msg = if updates::can_install() {
        format!(
            "Lumen 0.9.9 可供下载，您现在的版本是 {}。要现在下载吗？",
            updates::CURRENT_VERSION
        )
    } else {
        format!(
            "Lumen 0.9.9 可供下载，您现在的版本是 {}。当前安装方式需前往发布页下载新版本。",
            updates::CURRENT_VERSION
        )
    };
    assert!(!test.matching_points(update_win, &expected_msg).is_empty());
    assert!(!test.matching_points(update_win, "跳过这个版本").is_empty());
    assert!(!test.matching_points(update_win, "稍后").is_empty());
    assert!(test.matching_points(update_win, "关闭").is_empty());
    let primary_label = if updates::can_install() {
        "安装更新"
    } else {
        "前往下载"
    };
    assert!(!test.matching_points(update_win, primary_label).is_empty());

    // 点击「跳过这个版本」：关闭弹窗、写入 state.json，且顶栏不再显示该版本提醒。
    test.click_label(update_win, "跳过这个版本");
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.app.show_update_dialog);
    assert!(!test.is_open(update_win));
    assert_eq!(test.app.store.state.skipped_update_version, "0.9.9");
    assert!(test.matching_points(main, "新版本 0.9.9").is_empty());

    let reloaded = Store::load(test.app.store.root.clone());
    assert_eq!(reloaded.state.skipped_update_version, "0.9.9");

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn settings_update_dialog_is_parented_to_settings_and_cascades() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let settings = settings_window_id();
    let update_win = update_dialog_window_id();
    test.app.update_state_override = Some(updates::UpdateState::Checking);
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }

    // 模拟设置窗口手动检查更新弹出的更新窗口（从设置窗口上下文弹出）。
    test.app.open_update_dialog(true);
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(update_win));
    assert_eq!(test.app.dialog_parent(update_win), Some(settings));
    assert_eq!(
        test.app.window_options(update_win).parent,
        Some(settings),
        "从设置弹出的更新窗口应设置 .parent 为设置窗口"
    );
    assert!(
        !test.matching_points(update_win, "正在检查更新…").is_empty(),
        "手动检查时应弹出窗口展示正在检查更新状态"
    );

    // Esc 只关闭更新弹窗，不影响设置窗口。
    test.key_in(update_win, Key::Escape);
    for _ in 0..3 {
        test.frame();
    }
    assert!(!test.app.show_update_dialog);
    assert!(!test.is_open(update_win));
    assert!(test.app.show_settings);
    assert!(test.is_open(settings));

    // 再次打开后关闭设置窗口，子弹窗必须级联关闭且不会被重新打开。
    test.app.open_update_dialog(true);
    for _ in 0..2 {
        test.frame();
    }
    assert!(test.is_open(update_win));
    test.close_via_system(settings);
    for _ in 0..4 {
        test.frame();
    }
    assert!(!test.is_open(settings));
    assert!(!test.is_open(update_win));
    assert!(!test.app.show_update_dialog);

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn update_ui_action_mapping_covers_states_and_delivery() {
    let check = (UpdateUiAction::Check, true, "检查更新");
    assert_eq!(update_ui_action(&updates::UpdateState::Idle, false), check);
    assert_eq!(update_ui_action(&updates::UpdateState::Latest, true), check);
    assert_eq!(
        update_ui_action(&updates::UpdateState::Checking, true),
        (UpdateUiAction::None, false, "正在检查…")
    );
    let found = updates::UpdateState::Found {
        version: "0.2.0".into(),
        notes: String::new(),
    };
    assert_eq!(
        update_ui_action(&found, true),
        (UpdateUiAction::Install, true, "立即更新")
    );
    assert_eq!(
        update_ui_action(&found, false),
        (UpdateUiAction::OpenPage, true, "前往下载")
    );
    let downloading = updates::UpdateState::Downloading {
        version: "0.2.0".into(),
        percent: 42,
    };
    assert_eq!(
        update_ui_action(&downloading, true),
        (UpdateUiAction::None, false, "正在下载")
    );
    let ready = updates::UpdateState::Ready {
        version: "0.2.0".into(),
    };
    assert_eq!(
        update_ui_action(&ready, true),
        (UpdateUiAction::Restart, true, "重启并安装")
    );
    assert_eq!(
        update_ui_action(&updates::UpdateState::Failed("x".into()), true).0,
        UpdateUiAction::Check
    );
    assert_eq!(
        update_ui_action(&updates::UpdateState::InstallFailed("x".into()), true).0,
        UpdateUiAction::Install
    );
    assert_eq!(
        update_ui_action(&updates::UpdateState::Off, false).0,
        UpdateUiAction::OpenPage
    );
}

#[test]
fn legacy_state_without_auto_check_defaults_to_enabled() {
    let mut value = serde_json::to_value(AppState::default()).unwrap();
    value.as_object_mut().unwrap().remove("auto_check_update");
    let restored: AppState = serde_json::from_value(value).unwrap();
    assert!(restored.auto_check_update);
}

#[test]
fn about_page_renders_software_update_card_in_offscreen_settings_window() {
    let Ok(mut target) = cpui::Offscreen::new(940.0, 1500.0, 1.0) else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("lumen-update-ui-test-{}", Uuid::new_v4()));
    let mut app = Workbench::new(dir.clone());
    app.settings_section = "关于".into();
    app.show_settings = true;
    let win = settings_window_id();
    let open_ids = [cpui::Window::MAIN, win];
    let mut ctx = cpui::Context::new(Workbench::theme());
    ctx.set_locale(cpui::Locale::zh_cn());
    ctx.set_windows(win, &open_ids);
    for step in 0..3u64 {
        ctx.input.time = Some(std::time::Instant::now() + Duration::from_millis(step * 300));
        let _ = ctx.frame(&mut target, &mut app);
    }
    let labels: Vec<String> = ctx
        .accessibility()
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .map(str::to_owned)
        .collect();
    let has_switch = ctx
        .accessibility()
        .nodes
        .iter()
        .any(|(_, node)| node.role() == cpui::accesskit::Role::Switch);
    assert!(has_switch, "auto-check switch should be rendered");
    assert!(labels.iter().any(|l| l == "前往下载"), "labels: {labels:?}");
    assert!(labels.iter().any(|l| l == "发布页"), "labels: {labels:?}");
    assert!(
        labels.iter().any(|l| l == "关于"),
        "sidebar labels: {labels:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
