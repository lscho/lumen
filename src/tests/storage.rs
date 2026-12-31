use super::fixtures::*;
use super::harness::*;
use crate::api;
use crate::app::Page;
use crate::app::config::AppState;
use crate::app::state::Workbench;
use crate::app::window_spec::settings_window_id;
use crate::storage::paths::default_download_dir;
use crate::storage::paths::default_download_dir_with_home;
use crate::storage::paths::default_layer_split_dir;
use crate::storage::paths::expand_home_vars;
use crate::storage::paths::expand_user_path;
use crate::storage::paths::parse_xdg_download_dir;
use crate::storage::paths::resolve_layer_split_dir;
use crate::storage::paths::resolve_storage_dir;
use crate::storage::paths::user_home_dir;
use crate::storage::store::Store;
use crate::studio::generation::GenerationOutcome;
use cpui::Key;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

#[test]
fn storage_download_dir_parsing_and_path_expansion() {
    let home = Path::new("/home/tester");
    assert_eq!(
        parse_xdg_download_dir(
            "XDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/下载\"\n",
            home
        ),
        Some(PathBuf::from("/home/tester/下载"))
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=${HOME}/Custom", home),
        Some(PathBuf::from("/home/tester/Custom"))
    );
    assert_eq!(
        parse_xdg_download_dir(
            "  XDG_DOWNLOAD_DIR = ignored\nXDG_DOWNLOAD_DIR=\"/mnt/data/Downloads/\"\n",
            home
        ),
        Some(PathBuf::from("/mnt/data/Downloads"))
    );
    // XDG 规范中指向 $HOME 表示禁用该用户目录，相对路径也不合法，均应回退默认 Downloads。
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"$HOME/\"", home),
        None
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"Downloads\"", home),
        None
    );
    assert_eq!(
        parse_xdg_download_dir("XDG_DOWNLOAD_DIR=\"$HOMEBREW/dl\"", home),
        None
    );
    assert_eq!(
        expand_home_vars("$HOMEBREW/dl", home),
        PathBuf::from("$HOMEBREW/dl")
    );

    assert_eq!(
        expand_user_path("  \"~/Pictures/Lumen\"  "),
        user_home_dir().join("Pictures/Lumen")
    );
    assert_eq!(expand_user_path("~"), user_home_dir());
    assert!(expand_user_path("   ").as_os_str().is_empty());
    assert_eq!(resolve_storage_dir(""), default_download_dir());

    #[cfg(not(target_os = "windows"))]
    {
        let missing_home = Path::new("/tmp/lumen-nonexistent-home-for-xdg-test");
        assert_eq!(
            default_download_dir_with_home(missing_home),
            missing_home.join("Downloads")
        );
    }
}

#[test]
fn legacy_state_without_storage_dirs_defaults_to_downloads() {
    let mut value = serde_json::to_value(AppState::default()).unwrap();
    value.as_object_mut().unwrap().remove("text_to_image_dir");
    value.as_object_mut().unwrap().remove("image_to_image_dir");
    value
        .as_object_mut()
        .unwrap()
        .remove("generation_concurrency");
    value.as_object_mut().unwrap().remove("appearance");
    value.as_object_mut().unwrap().remove("layer_split_dir");
    let restored: AppState = serde_json::from_value(value).unwrap();
    assert!(restored.text_to_image_dir.is_empty());
    assert!(restored.image_to_image_dir.is_empty());
    assert!(restored.layer_split_dir.is_empty());
    assert_eq!(restored.generation_concurrency, 3);
    assert_eq!(restored.appearance, "dark");
}

#[test]
fn storage_prepare_and_apply_validates_and_persists_dirs() {
    let root = std::env::temp_dir().join(format!("lumen-storage-apply-{}", Uuid::new_v4()));
    let mut app = Workbench::new(root.clone());

    assert_eq!(app.text_to_image_storage_dir(), default_download_dir());
    assert_eq!(app.image_to_image_storage_dir(), default_download_dir());
    assert_eq!(
        app.layer_split_storage_dir(),
        default_layer_split_dir(),
        "智能分层默认保存到系统下载目录下的独立文件夹"
    );
    assert!(
        app.layer_split_storage_dir().ends_with("Lumen 智能分层"),
        "智能分层默认目录应带独立子文件夹"
    );

    let t2i_dir = root.join("custom-t2i");
    app.apply_storage_dir_input(false, &t2i_dir.to_string_lossy());
    assert!(t2i_dir.is_dir());
    assert_eq!(app.store.state.text_to_image_dir, t2i_dir.to_string_lossy());
    assert_eq!(app.text_to_image_dir_input, t2i_dir.to_string_lossy());

    let i2i_dir = root.join("custom-i2i");
    app.apply_storage_dir_input(true, &format!("\"{}\"", i2i_dir.display()));
    assert!(i2i_dir.is_dir());
    assert_eq!(
        app.store.state.image_to_image_dir,
        i2i_dir.to_string_lossy()
    );

    // 持久化到 state.json 后重新加载依然保留自定义目录。
    let reloaded = Store::load(root.clone());
    assert_eq!(
        resolve_storage_dir(&reloaded.state.text_to_image_dir),
        t2i_dir
    );
    assert_eq!(
        resolve_storage_dir(&reloaded.state.image_to_image_dir),
        i2i_dir
    );

    // 父路径是普通文件时无法创建目录：设置失败且不破坏原配置。
    let blocker = root.join("blocker-file");
    fs::write(&blocker, b"file").unwrap();
    app.apply_storage_dir_input(false, &blocker.join("sub").to_string_lossy());
    assert_eq!(app.store.state.text_to_image_dir, t2i_dir.to_string_lossy());
    assert!(
        app.settings_notice
            .as_deref()
            .unwrap_or_default()
            .contains("失败")
    );

    // 智能分层保存目录独立配置：校验、持久化、保留原值，清空后恢复默认子文件夹。
    let ls_dir = root.join("custom-layer-split");
    app.apply_layer_split_dir_input(&ls_dir.to_string_lossy());
    assert!(ls_dir.is_dir());
    assert_eq!(app.store.state.layer_split_dir, ls_dir.to_string_lossy());
    assert_eq!(app.layer_split_dir_input, ls_dir.to_string_lossy());
    assert_eq!(app.layer_split_storage_dir(), ls_dir);
    let reloaded = Store::load(root.clone());
    assert_eq!(
        resolve_layer_split_dir(&reloaded.state.layer_split_dir),
        ls_dir
    );
    app.apply_layer_split_dir_input(&blocker.join("ls").to_string_lossy());
    assert_eq!(
        app.store.state.layer_split_dir,
        ls_dir.to_string_lossy(),
        "非法智能分层目录不应覆盖原配置"
    );
    assert!(
        app.settings_notice
            .as_deref()
            .unwrap_or_default()
            .contains("失败")
    );
    app.apply_layer_split_dir_input("");
    assert!(app.store.state.layer_split_dir.is_empty());
    assert_eq!(app.layer_split_storage_dir(), default_layer_split_dir());
    assert_eq!(
        app.layer_split_dir_input,
        default_layer_split_dir().to_string_lossy()
    );

    // 清空输入保存即恢复文生图默认，且不影响图生图自定义目录。
    app.apply_storage_dir_input(false, "");
    assert!(app.store.state.text_to_image_dir.is_empty());
    assert_eq!(
        app.text_to_image_dir_input,
        default_download_dir().to_string_lossy()
    );
    assert_eq!(app.image_to_image_storage_dir(), i2i_dir);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn storage_apply_generation_writes_to_configured_dirs_and_falls_back() {
    let root = std::env::temp_dir().join(format!("lumen-storage-gen-{}", Uuid::new_v4()));
    let mut app = Workbench::new(root.clone());
    let t2i_dir = root.join("out-t2i");
    let i2i_dir = root.join("out-i2i");
    app.apply_storage_dir_input(false, &t2i_dir.to_string_lossy());
    app.apply_storage_dir_input(true, &i2i_dir.to_string_lossy());

    let png = storage_test_png_bytes();
    // 文生图结果落到文生图目录；即使结果返回时界面切到了图生图模式，outcome 记录的 save_dir 依然生效。
    app.generation_mode = 1;
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png.clone(),
            mime_type: "image/png".into(),
        }]),
        prompt: "一只猫".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: t2i_dir.clone(),
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&t2i_dir));
    assert!(app.studio_paths[0].is_file());
    assert_eq!(fs::read_dir(&i2i_dir).map(|it| it.count()).unwrap_or(0), 0);

    // 图生图结果落到图生图目录。
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png.clone(),
            mime_type: "image/png".into(),
        }]),
        prompt: "换成夜景".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: i2i_dir.clone(),
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&i2i_dir));
    assert!(app.studio_paths[0].is_file());

    // 历史记录仍通过 SQLite 找到绝对路径，资料库 load_assets 也通过 asset_order 找回外部目录图片。
    assert_eq!(app.db.load_history("", "全部").len(), 2);
    let reloaded_store = Store::load(root.clone());
    let reloaded_assets = reloaded_store.load_assets();
    assert!(
        app.local_assets
            .iter()
            .filter(|p| p.starts_with(&t2i_dir) || p.starts_with(&i2i_dir))
            .all(|p| reloaded_assets.contains(p))
    );

    // 自定义目录失效（被普通文件阻挡）时自动回退到原资料库 assets 目录，不丢已生成的图。
    let blocker = root.join("dir-blocker");
    fs::write(&blocker, b"file").unwrap();
    let bad_dir = blocker.join("cannot-create");
    let fallback_expected = app.current_assets_dir();
    app.apply_generation(GenerationOutcome {
        result: Ok(vec![api::ImageResult {
            bytes: png,
            mime_type: "image/png".into(),
        }]),
        prompt: "回退测试".into(),
        provider: "测试接口".into(),
        model: "gpt-image-test".into(),
        quantity: 1,
        save_dir: bad_dir,
    });
    assert_eq!(app.studio_paths.len(), 1);
    assert!(app.studio_paths[0].starts_with(&fallback_expected));
    assert!(app.studio_paths[0].is_file());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn storage_settings_page_renders_and_supports_input_dialog_and_reset() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let win = settings_window_id();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(win));

    test.click_label(win, "通用");
    assert_eq!(test.app.settings_section, "通用");
    for label in ["文生图保存位置", "图生图保存位置", "智能分层保存位置"] {
        assert!(
            !test.matching_points(win, label).is_empty(),
            "通用设置页应展示 {label}"
        );
    }
    assert!(
        test.matching_points(win, "系统下载目录").is_empty(),
        "不应展示系统下载目录信息行"
    );

    // 搜索「存储」直接定位到合并后的「通用」设置页。
    test.app.settings_section = "接口".into();
    test.app.settings_query = "存储".into();
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.settings_section, "通用");
    test.app.settings_query.clear();
    test.frame();

    // 文生图：聚焦输入框 -> 全选 -> 输入新目录 -> 回车生效。
    let t2i_target = test.app.store.root.join("ui-t2i");
    test.click_label(win, "文生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.type_in(win, &t2i_target.to_string_lossy());
    test.key_in(win, Key::Enter);
    assert_eq!(
        test.app.store.state.text_to_image_dir,
        t2i_target.to_string_lossy()
    );
    assert!(t2i_target.is_dir());

    // 图生图：输入后未回车前不立即写入配置，点击出现的「保存」按钮后生效。
    let i2i_target = test.app.store.root.join("ui-i2i");
    test.click_label(win, "图生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.type_in(win, &i2i_target.to_string_lossy());
    assert!(
        test.app.store.state.image_to_image_dir.is_empty(),
        "仅输入未提交时不应写入存储配置"
    );
    assert!(!test.matching_points(win, "保存图生图存储位置").is_empty());
    test.click_label(win, "保存图生图存储位置");
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        i2i_target.to_string_lossy()
    );

    // 原生文件夹选择器：选择图生图目录返回真实目录路径后立即应用。
    let picked = test.app.store.root.join("picked-i2i");
    fs::create_dir_all(&picked).unwrap();
    test.click_label(win, "选择图生图存储位置");
    test.complete_last_dialog(win, Some(picked.clone()));
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );

    // 系统无法打开文件夹选择器时给出错误提示且不破坏原配置。
    test.click_label(win, "选择图生图存储位置");
    test.complete_last_dialog(win, None);
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );
    assert!(
        test.app
            .settings_notice
            .as_deref()
            .unwrap_or_default()
            .contains("失败")
    );

    // 不显示重置按钮；清空输入后回车即恢复默认下载目录。
    assert!(
        test.matching_points(win, "恢复文生图存储位置默认")
            .is_empty()
    );
    test.click_label(win, "文生图存储位置路径输入");
    test.key_in(win, Key::SelectAll);
    test.key_in(win, Key::Backspace);
    test.key_in(win, Key::Enter);
    assert!(test.app.store.state.text_to_image_dir.is_empty());
    assert_eq!(
        test.app.text_to_image_dir_input,
        default_download_dir().to_string_lossy()
    );

    // 无效输入报错且不覆盖已保存的图生图目录。
    let blocker = test.app.store.root.join("ui-blocker");
    fs::write(&blocker, b"file").unwrap();
    test.app
        .apply_storage_dir_input(true, &blocker.join("nested").to_string_lossy());
    assert_eq!(
        test.app.store.state.image_to_image_dir,
        picked.to_string_lossy()
    );

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn general_settings_configure_concurrency_and_three_appearance_modes() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let main = cpui::Window::MAIN;
    let win = settings_window_id();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    assert!(test.is_open(win));
    assert!(crate::theme::is_dark(), "默认应为深色外观");

    // 「存储」「外观」已合并为「通用」：旧分区值自动迁移。
    test.app.settings_section = "外观".into();
    test.frame();
    assert_eq!(test.app.settings_section, "通用");
    test.app.settings_section = "存储".into();
    test.frame();
    assert_eq!(test.app.settings_section, "通用");

    for label in [
        "生图并发上限",
        "界面主题",
        "文生图保存位置",
        "图生图保存位置",
        "智能分层保存位置",
    ] {
        assert!(
            !test.matching_points(win, label).is_empty(),
            "通用设置页应展示 {label}"
        );
    }
    for old in ["存储", "外观"] {
        assert!(
            test.matching_points(win, old).is_empty(),
            "设置侧栏不应再保留独立的「{old}」分区"
        );
    }

    // 搜索「并发」直接定位到通用页。
    test.app.settings_section = "接口".into();
    test.app.settings_query = "并发".into();
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(test.app.settings_section, "通用");
    test.app.settings_query.clear();
    test.frame();

    // 生图并发上限：下拉选择 5 个后立即生效并持久化。
    let pt = scroll_window_to_label(&mut test, win, "生图并发上限选择", 640.0);
    test.click_in(win, pt);
    test.frame();
    test.click_label(win, "5 个");
    test.frame();
    assert_eq!(test.app.generation_concurrency, 5);
    assert_eq!(test.app.store.state.generation_concurrency, 5);
    let reloaded = Store::load(test.app.store.root.clone());
    assert_eq!(reloaded.state.generation_concurrency, 5);

    // 界面主题：三选一（浅色 / 深色 / 跟随系统）。
    let pt = scroll_window_to_label(&mut test, win, "界面主题选择", 760.0);
    test.click_in(win, pt);
    test.frame();
    for option in ["浅色", "深色", "跟随系统"] {
        assert!(
            !test.matching_points(win, option).is_empty(),
            "外观选择应提供「{option}」选项"
        );
    }
    test.click_label(win, "浅色");
    for _ in 0..4 {
        test.frame();
    }
    assert_eq!(test.app.appearance, "light");
    assert_eq!(test.app.store.state.appearance, "light");
    let reloaded = Store::load(test.app.store.root.clone());
    assert_eq!(reloaded.state.appearance, "light");
    assert!(
        !test.win_ctx(main).theme().is_dark(),
        "选择浅色后 CPUI 主题应切换为浅色"
    );
    assert!(!crate::theme::is_dark(), "浅色调色板应生效");
    assert_eq!(
        crate::theme::c().bg,
        Workbench::light_theme().background,
        "浅色下视图调色板与浅色主题背景一致"
    );
    assert_ne!(
        crate::theme::c().bg,
        Workbench::theme().background,
        "浅色与深色调色板背景应有区分"
    );

    // 跟随系统：离屏测试环境系统为浅色，应解析为浅色主题。
    let pt = scroll_window_to_label(&mut test, win, "界面主题选择", 760.0);
    test.click_in(win, pt);
    test.frame();
    test.click_label(win, "跟随系统");
    for _ in 0..4 {
        test.frame();
    }
    assert_eq!(test.app.appearance, "system");
    assert!(!crate::theme::is_dark());

    // 深色：切回深色主题与调色板。
    let pt = scroll_window_to_label(&mut test, win, "界面主题选择", 760.0);
    test.click_in(win, pt);
    test.frame();
    test.click_label(win, "深色");
    for _ in 0..4 {
        test.frame();
    }
    assert_eq!(test.app.appearance, "dark");
    assert!(crate::theme::is_dark());
    assert!(test.win_ctx(main).theme().is_dark());
    assert_eq!(crate::theme::c().bg, Workbench::theme().background);

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn general_settings_configure_layer_split_storage_dir() {
    let Some(mut test) = CanvasTest::new(1440.0, 920.0) else {
        return;
    };
    let win = settings_window_id();
    test.app.show_settings = true;
    for _ in 0..3 {
        test.frame();
    }
    test.click_label(win, "通用");
    for _ in 0..2 {
        test.frame();
    }
    assert!(!test.matching_points(win, "智能分层保存位置").is_empty());

    // 输入新目录并回车生效，持久化到 state.json。
    let target = test.app.store.root.join("custom-layer-split");
    let pt = scroll_window_to_label(&mut test, win, "智能分层存储位置路径输入", 640.0);
    test.click_in(win, pt);
    test.key_in(win, Key::SelectAll);
    test.type_in(win, &target.to_string_lossy());
    test.key_in(win, Key::Enter);
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(
        test.app.store.state.layer_split_dir,
        target.to_string_lossy()
    );
    assert!(target.is_dir());
    let reloaded = Store::load(test.app.store.root.clone());
    assert_eq!(reloaded.state.layer_split_dir, target.to_string_lossy());
    assert_eq!(test.app.layer_split_storage_dir(), target);

    // 原生目录选择器选择新目录后立即生效，任务列表改为从新目录读取。
    let picked = test.app.store.root.join("picked-layer-split");
    fs::create_dir_all(&picked).unwrap();
    let pt = scroll_window_to_label(&mut test, win, "选择智能分层存储位置", 640.0);
    test.click_in(win, pt);
    test.complete_last_dialog(win, Some(picked.clone()));
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(
        test.app.store.state.layer_split_dir,
        picked.to_string_lossy()
    );
    assert_eq!(test.app.layer_split_storage_dir(), picked);

    // 打开智能分层页后任务列表跟随新的保存目录重新加载。
    test.app.page = Page::LayerSplit;
    test.app.show_settings = false;
    for _ in 0..2 {
        test.frame();
    }
    assert_eq!(
        test.app.layer_split.tasks_dir.as_deref(),
        Some(picked.as_path())
    );

    let root = test.app.store.root.clone();
    let _ = fs::remove_dir_all(&root);
}
