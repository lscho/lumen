//! 应用内检查、下载、Ed25519 验签与安装更新（参考 Winc 的更新器架构）。
//!
//! - 更新源：GitHub Releases `releases/latest/download` 下的 `appcast-<os>-<arch>.xml`
//!   （文件名中 `<arch>` 取 Rust `std::env::consts::ARCH`），由 CI 用 `UPDATE_PRIVATE_KEY` 签名。
//! - 客户端公钥：优先取编译期环境变量 `UPDATE_PUBLIC_KEY`，否则取仓库内 `release/updates.pub`。
//! - 先验 appcast 末尾的 Sparkle 签名注释，再按 OS、架构和当前安装形态筛选更新项；
//!   下载后核对文件长度和 Ed25519 签名，并记录 SHA-256 防止校验后调包。
//! - 可原地升级的安装（macOS 可写目录中的 `.app`、Windows NSIS、Linux AppImage）在下载核对后
//!   等待应用退出再替换并重启；其他安装方式（macOS 只读位置、Windows 便携 zip、Linux deb 等）
//!   只提醒并打开下载页（[`Delivery::Download`]）。

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

#[cfg(target_os = "linux")]
#[path = "updates/linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "updates/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "updates/windows.rs"]
mod platform;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_CHANNEL_BASE: &str = "https://github.com/lscho/lumen/releases/latest/download";
const DEFAULT_RELEASES_PAGE: &str = "https://github.com/lscho/lumen/releases";
const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_INTERVAL: Duration = Duration::from_secs(86_400);
const CHECK_POLL: Duration = Duration::from_secs(600);
const FEED_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_BODY_TIMEOUT: Duration = Duration::from_secs(1800);
const MAX_FEED_BYTES: u64 = 2 * 1024 * 1024;
const SPARKLE_NS: &str = "http://www.andymatuschak.org/xml-namespaces/sparkle";
const USER_AGENT: &str = concat!("Lumen-Updater/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// 由应用下载、验签并在退出后安装。
    Install,
    /// 只提醒新版本，引导到下载页获取。
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    /// 未内置有效更新公钥，自动更新停用。
    Off,
    /// 尚未检查或检查空闲。
    Idle,
    Checking,
    Latest,
    Found {
        version: String,
        notes: String,
    },
    Downloading {
        version: String,
        percent: u8,
    },
    Ready {
        version: String,
    },
    Failed(String),
    InstallFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    version: String,
    url: String,
    length: u64,
    signature: [u8; 64],
    notes: String,
}

struct Updater {
    feed_url: String,
    key: VerifyingKey,
    target: Option<PathBuf>,
    delivery: Delivery,
}

struct Work {
    busy: bool,
    state: UpdateState,
    item: Option<Item>,
    ready: Option<platform::Prepared>,
}

static UPDATER: OnceLock<Updater> = OnceLock::new();
static WAKER: OnceLock<cpui::Waker> = OnceLock::new();
static WORK: Mutex<Work> = Mutex::new(Work {
    busy: false,
    state: UpdateState::Off,
    item: None,
    ready: None,
});
static RELAUNCH: AtomicBool = AtomicBool::new(false);
static AUTO_CHECK: AtomicBool = AtomicBool::new(true);

/// 应用启动时调用一次；根据内置公钥和当前安装位置决定更新方式并启动周期检查线程。
pub fn start(auto_check: bool) {
    AUTO_CHECK.store(auto_check, Ordering::Relaxed);
    if UPDATER.get().is_some() {
        return;
    }
    let embedded_key = option_env!("UPDATE_PUBLIC_KEY")
        .map(str::to_owned)
        .unwrap_or_else(|| include_str!("../release/updates.pub").to_owned());
    let channel_base = option_env!("UPDATE_CHANNEL_URL")
        .unwrap_or(DEFAULT_CHANNEL_BASE)
        .trim()
        .trim_end_matches('/');
    let Some(key) = public_key(&embedded_key) else {
        work(|w| w.state = UpdateState::Off);
        return;
    };
    if channel_base.is_empty() {
        work(|w| w.state = UpdateState::Off);
        return;
    }
    let feed_url = format!(
        "{channel_base}/appcast-{}-{}.xml",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let target = platform::locate();
    let delivery = if target.is_some() {
        Delivery::Install
    } else {
        Delivery::Download
    };
    let initial_state = match platform::take_last_error() {
        Some(error) => UpdateState::InstallFailed(error),
        None => UpdateState::Idle,
    };
    let updater = Updater {
        feed_url,
        key,
        target,
        delivery,
    };
    if UPDATER.set(updater).is_err() {
        return;
    }
    work(move |w| w.state = initial_state);
    std::thread::spawn(|| {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if AUTO_CHECK.load(Ordering::Relaxed) {
                check();
            }
            // 按系统时间计：电脑睡眠时不计线程休眠，唤醒后最迟一个 CHECK_POLL 内补查。
            let checked = std::time::SystemTime::now();
            while checked
                .elapsed()
                .is_ok_and(|passed| passed < CHECK_INTERVAL)
            {
                std::thread::sleep(CHECK_POLL);
            }
        }
    });
}

/// 在主窗口首帧传入 `ui.waker()`，后台进度和结果会立即唤醒事件循环重绘。
pub fn set_waker(waker: cpui::Waker) {
    if WAKER.set(waker).is_ok() {
        wake_ui();
    }
}

pub fn state() -> UpdateState {
    work(|w| w.state.clone())
}

pub fn can_install() -> bool {
    UPDATER
        .get()
        .is_some_and(|u| u.delivery == Delivery::Install && u.target.is_some())
}

pub fn delivery_hint() -> &'static str {
    if UPDATER.get().is_none() {
        return "当前构建未内置更新公钥，已停用自动检查。";
    }
    if can_install() {
        return "支持应用内下载、签名校验并安装，重启后生效。";
    }
    if cfg!(target_os = "macos") {
        "当前应用位置不支持原地更新（如磁盘映像或构建目录），请前往发布页下载新版本。"
    } else if cfg!(windows) {
        "当前为便携版运行，不支持原地更新，请下载安装包升级（安装包支持应用内更新）。"
    } else {
        "仅 AppImage 格式支持应用内原地更新，其他安装方式请前往发布页下载升级。"
    }
}

pub fn set_auto_check(enabled: bool) {
    AUTO_CHECK.store(enabled, Ordering::Relaxed);
}

/// 立即在后台检查更新（手动点击或周期调度共用）；忙碌或已有待重启更新时忽略。
pub fn check() {
    let Some(updater) = UPDATER.get() else {
        work(|w| w.state = UpdateState::Off);
        return;
    };
    if work(|w| w.ready.is_some()) || !begin() {
        return;
    }
    work(|w| w.state = UpdateState::Checking);
    wake_ui();
    let feed_url = updater.feed_url.clone();
    let key = updater.key;
    std::thread::spawn(move || {
        let newer = fetch_feed(&feed_url, &key)
            .and_then(|xml| newest_for_current_install(&xml))
            .map(|found| {
                found.filter(|item| compare_versions(&item.version, CURRENT_VERSION).is_gt())
            });
        let next_state = match &newer {
            Ok(Some(item)) => UpdateState::Found {
                version: item.version.clone(),
                notes: item.notes.clone(),
            },
            Ok(None) => UpdateState::Latest,
            Err(error) => UpdateState::Failed(error.clone()),
        };
        work(|w| {
            w.busy = false;
            if let Ok(Some(item)) = &newer {
                w.item = Some(item.clone());
            }
            w.state = next_state;
        });
        wake_ui();
    });
}

/// 下载并核对上次检查找到的新版本（仅 `can_install()` 为真时执行）；未检查过则先检查。
pub fn install() {
    let Some(updater) = UPDATER.get() else {
        return;
    };
    if updater.delivery != Delivery::Install {
        return;
    }
    let Some(target) = updater.target.clone() else {
        return;
    };
    if work(|w| w.ready.is_some()) {
        return;
    }
    let Some(item) = work(|w| w.item.clone()) else {
        check();
        return;
    };
    if !begin() {
        return;
    }
    work(|w| {
        w.state = UpdateState::Downloading {
            version: item.version.clone(),
            percent: 0,
        };
    });
    wake_ui();
    std::thread::spawn(move || {
        let version = item.version.clone();
        let progress_version = version.clone();
        let last_percent = std::cell::Cell::new(u8::MAX);
        let progress = |percent: u8| {
            if percent != last_percent.replace(percent) {
                let shown = progress_version.clone();
                work(|w| {
                    w.state = UpdateState::Downloading {
                        version: shown,
                        percent,
                    };
                });
                wake_ui();
            }
        };
        let result = platform::prepare(&item, &target, &updater.key, &progress);
        let next_state = match &result {
            Ok(_) => UpdateState::Ready { version },
            Err(error) => UpdateState::InstallFailed(error.clone()),
        };
        work(|w| {
            w.busy = false;
            if let Ok(prepared) = result {
                w.ready = Some(prepared);
            }
            w.state = next_state;
        });
        wake_ui();
    });
}

/// 标记退出后自动启动新版本；调用方随后保存状态并调用 `ui.quit()`。
pub fn restart() {
    RELAUNCH.store(true, Ordering::Relaxed);
}

/// 在 `main()` 中 `cpui::run` 正常返回之后调用：把已验签的安装交给退出后更新程序。
pub fn after_exit() {
    let prepared = work(|w| w.ready.take());
    let Some(prepared) = prepared else {
        return;
    };
    let relaunch = RELAUNCH.load(Ordering::Relaxed);
    platform::after_exit(&prepared, relaunch);
}

/// 用系统默认浏览器打开发布页（`version` 为 `None` 时打开最新发布页）。
fn releases_page_base() -> String {
    let channel = option_env!("UPDATE_CHANNEL_URL")
        .unwrap_or(DEFAULT_CHANNEL_BASE)
        .trim()
        .trim_end_matches('/');
    match channel.strip_suffix("/releases/latest/download") {
        Some(repo_base) => format!("{repo_base}/releases"),
        None => DEFAULT_RELEASES_PAGE.to_string(),
    }
}

pub fn open_release_page(version: Option<&str>) -> Result<(), String> {
    let base = releases_page_base();
    let url = match version {
        Some(v) if !v.trim().is_empty() => {
            format!("{base}/tag/v{}", v.trim().trim_start_matches('v'))
        }
        _ => format!("{base}/latest"),
    };
    open_url(&url)
}

fn open_url(url: &str) -> Result<(), String> {
    if !openable_url(url) {
        return Err("仅允许打开 http/https 链接".to_string());
    }
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // 不经 cmd /c start，避免 `&`、`|`、`%` 被命令解释器二次解析。
        let mut cmd = Command::new("rundll32.exe");
        cmd.arg("url.dll,FileProtocolHandler");
        cmd
    } else {
        Command::new("xdg-open")
    };
    let spawned = command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    spawned
        .map(|_| ())
        .map_err(|error| format!("无法打开浏览器：{error}"))
}

fn openable_url(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    })
}

fn wake_ui() {
    if let Some(waker) = WAKER.get() {
        waker.wake();
    }
}

fn work<T>(f: impl FnOnce(&mut Work) -> T) -> T {
    let mut guard = WORK.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut guard)
}

fn begin() -> bool {
    work(|w| !std::mem::replace(&mut w.busy, true))
}

fn temp_update_dir() -> PathBuf {
    std::env::temp_dir().join("lumen-update")
}

fn take_last_error_in(dir: &Path) -> Option<String> {
    let log = dir.join("install-error.log");
    let text = fs::read_to_string(&log).ok()?;
    let _ = fs::remove_file(&log);
    let line = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    Some(line.chars().take(200).collect())
}

fn fetch_feed(url: &str, key: &VerifyingKey) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(FEED_TIMEOUT))
        .timeout_recv_body(Some(FEED_TIMEOUT))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/xml, text/xml, */*")
        .call()
        .map_err(|error| format!("获取更新源失败：{error}"))?;
    let mut reader = response.body_mut().as_reader();
    let mut bytes = Vec::with_capacity(64 * 1024);
    reader
        .by_ref()
        .take(MAX_FEED_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取更新源失败：{error}"))?;
    if bytes.len() as u64 > MAX_FEED_BYTES {
        return Err("更新源文件过大，已拒绝处理".to_string());
    }
    let signed =
        signed_part(&bytes, key).ok_or_else(|| "更新源签名无效，已拒绝更新".to_string())?;
    let text = std::str::from_utf8(signed).map_err(|_| "更新源不是有效 UTF-8 文本".to_string())?;
    if !text.contains("<rss") || !text.contains("</rss>") {
        return Err("更新源格式无效".to_string());
    }
    Ok(text.to_owned())
}

/// appcast 末尾 Sparkle 签名注释所签的内容；签名通过返回开头 `length` 个字节。
fn signed_part<'a>(feed: &'a [u8], key: &VerifyingKey) -> Option<&'a [u8]> {
    const MARK: &[u8] = b"<!-- sparkle-signatures:";
    let at = feed.windows(MARK.len()).rposition(|w| w == MARK)?;
    let comment = std::str::from_utf8(&feed[at + MARK.len()..]).ok()?;
    let comment = &comment[..comment.find("-->")?];
    let field = |name: &str| {
        comment
            .lines()
            .filter_map(|line| line.trim().split_once(':'))
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim())
    };
    let signature: [u8; 64] = BASE64.decode(field("edSignature")?).ok()?.try_into().ok()?;
    let length: usize = field("length")?.parse().ok()?;
    let signed = feed.get(..length).filter(|_| length <= at)?;
    key.verify_strict(signed, &Signature::from_bytes(&signature))
        .ok()
        .map(|()| signed)
}

fn newest_for_current_install(xml: &str) -> Result<Option<Item>, String> {
    if roxmltree::Document::parse(xml).is_err() {
        return Err("更新清单 XML 解析失败".to_string());
    }
    let os_version = current_os_version();
    Ok(newest_for_installer(
        xml,
        std::env::consts::OS,
        std::env::consts::ARCH,
        platform::installer_kind(),
        os_version.as_deref(),
    ))
}

fn current_os_version() -> Option<String> {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    }
}

/// 从 appcast 中挑出本机 `os`、`arch`（及可选安装类型）版本号最大且系统版本满足要求的一项。
fn newest_for_installer(
    xml: &str,
    os: &str,
    arch: &str,
    installer: Option<&str>,
    system_version: Option<&str>,
) -> Option<Item> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let parsed = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "item")
        .filter_map(|node| {
            let text = |name: &str| {
                node.children()
                    .find(|c| c.has_tag_name((SPARKLE_NS, name)))
                    .and_then(|c| c.text())
                    .map(str::trim)
            };
            let version = text("shortVersionString").or_else(|| text("version"))?;
            let minimum_system_version = text("minimumSystemVersion")
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            if let (Some(min), Some(current)) = (&minimum_system_version, system_version)
                && compare_versions(current, min).is_lt()
            {
                return None;
            }
            let enclosure = node.children().find(|c| {
                c.has_tag_name("enclosure")
                    && c.attribute((SPARKLE_NS, "os")) == Some(os)
                    && c.attribute("arch") == Some(arch)
                    && installer.is_none_or(|kind| c.attribute("installer") == Some(kind))
            })?;
            let signature: [u8; 64] = BASE64
                .decode(enclosure.attribute((SPARKLE_NS, "edSignature"))?)
                .ok()?
                .try_into()
                .ok()?;
            let notes = node
                .children()
                .find(|c| c.tag_name().name() == "description")
                .and_then(|c| c.text())
                .unwrap_or_default()
                .trim()
                .to_string();
            Some(Item {
                version: version.to_owned(),
                url: enclosure.attribute("url")?.to_owned(),
                length: enclosure.attribute("length")?.parse().ok()?,
                signature,
                notes,
            })
        });
    parsed.max_by(|a, b| compare_versions(&a.version, &b.version))
}

/// 语义化版本比较（包含预发布优先级；忽略 `+build` 后缀，允许前导 `v`）。
fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    fn parse(value: &str) -> (Vec<u64>, Option<String>) {
        let value = value.trim().trim_start_matches('v');
        let value = value.split('+').next().unwrap_or(value);
        let (core, pre) = value
            .split_once('-')
            .map_or((value, None), |(c, p)| (c, Some(p.to_string())));
        let mut core: Vec<u64> = core
            .split('.')
            .map(|n| n.trim().parse().unwrap_or(0))
            .collect();
        core.resize(core.len().max(3), 0);
        (core, pre)
    }
    let (ac, ap) = parse(a);
    let (bc, bp) = parse(b);
    ac.cmp(&bc).then_with(|| match (ap, bp) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => {
            let mut aa = a.split('.');
            let mut bb = b.split('.');
            loop {
                let (left, right) = match (aa.next(), bb.next()) {
                    (None, None) => return std::cmp::Ordering::Equal,
                    (None, _) => return std::cmp::Ordering::Less,
                    (_, None) => return std::cmp::Ordering::Greater,
                    (Some(x), Some(y)) => (x, y),
                };
                let numeric = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
                let order = match (numeric(left), numeric(right)) {
                    (true, true) => {
                        let l = left.trim_start_matches('0');
                        let r = right.trim_start_matches('0');
                        l.len().cmp(&r.len()).then_with(|| l.cmp(r))
                    }
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => left.cmp(right),
                };
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    })
}

fn percent(done: u64, length: u64) -> u8 {
    if length == 0 {
        return 0;
    }
    u8::try_from(done.min(length) * 100 / length).unwrap_or(100)
}

fn verify(item: &Item, bytes: &[u8], key: &VerifyingKey) -> Result<(), String> {
    if bytes.len() as u64 != item.length {
        return Err(format!(
            "更新包大小不一致（预期 {} 字节，实际 {} 字节）",
            item.length,
            bytes.len()
        ));
    }
    key.verify_strict(bytes, &Signature::from_bytes(&item.signature))
        .map_err(|_| "更新包 Ed25519 签名校验失败".to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn cannot_write(dir: &Path, error: &std::io::Error) -> String {
    format!("无法写入更新目录 {}：{error}", dir.display())
}

/// 流式下载 `url` 到 `path`：限制最大字节数防止撑爆磁盘，按字节进度回调百分比，失败清理残留。
fn download(url: &str, path: &Path, length: u64, progress: &dyn Fn(u8)) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(FEED_TIMEOUT))
        .timeout_recv_body(Some(DOWNLOAD_BODY_TIMEOUT))
        .build()
        .into();
    let result = (|| -> Result<(), String> {
        let mut response = agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/octet-stream, */*")
            .call()
            .map_err(|error| format!("下载更新包失败：{error}"))?;
        let mut reader = response.body_mut().as_reader();
        let file = fs::File::create(path).map_err(|error| cannot_write(path, &error))?;
        let mut writer = std::io::BufWriter::new(file);
        let mut buffer = vec![0u8; 64 * 1024];
        let mut done: u64 = 0;
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|error| format!("读取更新数据失败：{error}"))?;
            if read == 0 {
                break;
            }
            done += read as u64;
            if length > 0 && done > length {
                return Err("下载的更新包超出预期大小，已终止".to_string());
            }
            writer
                .write_all(&buffer[..read])
                .map_err(|error| format!("写入更新包失败：{error}"))?;
            progress(percent(done, length));
        }
        writer
            .flush()
            .map_err(|error| format!("保存更新包失败：{error}"))?;
        drop(writer);
        if done != length {
            return Err(format!(
                "更新包下载不完整（预期 {length} 字节，实际 {done} 字节）"
            ));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn public_key(base64_text: &str) -> Option<VerifyingKey> {
    let bytes: [u8; 32] = BASE64.decode(base64_text.trim()).ok()?.try_into().ok()?;
    VerifyingKey::from_bytes(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_keypair() -> (SigningKey, VerifyingKey) {
        let seed = [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 26, 27, 28, 29, 30, 31, 32,
        ];
        let signing = SigningKey::from_bytes(&seed);
        let verifying = signing.verifying_key();
        (signing, verifying)
    }

    fn sample_feed(version: &str, pkg: &[u8], signing: &SigningKey) -> String {
        let sig = BASE64.encode(signing.sign(pkg).to_bytes());
        let len = pkg.len();
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <rss version=\"2.0\" xmlns:sparkle=\"{SPARKLE_NS}\">\n  <channel>\n    <item>\n\
             <sparkle:shortVersionString>{version}</sparkle:shortVersionString>\n\
             <description><![CDATA[修复 & 优化]]></description>\n\
             <enclosure url=\"https://example.test/pkg.zip\" length=\"{len}\" type=\"application/octet-stream\" sparkle:os=\"macos\" arch=\"aarch64\" installer=\"app\" sparkle:edSignature=\"{sig}\"/>\n\
             </item>\n  </channel>\n</rss>"
        )
    }

    #[test]
    fn compares_semver_with_prerelease_rules() {
        assert!(compare_versions("0.2.0", "0.1.0").is_gt());
        assert!(compare_versions("0.10.0", "0.9.9").is_gt());
        assert!(compare_versions("1.0.0", "1.0.0-beta.1").is_gt());
        assert!(compare_versions("1.0.0-beta.2", "1.0.0-beta.1").is_gt());
        assert!(compare_versions("1.0.0-beta.10", "1.0.0-beta.2").is_gt());
        assert!(compare_versions("1.0.0-alpha", "1.0.0-alpha.1").is_lt());
        assert!(compare_versions("1.0.0-alpha.1", "1.0.0-beta.1").is_lt());
        assert!(compare_versions("v0.2.0+build.5", "0.2.0").is_eq());
        assert!(compare_versions("0.2", "0.2.0").is_eq());
    }

    #[test]
    fn verifies_feed_signature_and_rejects_tampering() {
        let (signing, verifying) = test_keypair();
        let pkg = b"update package bytes";
        let xml = sample_feed("0.2.0", pkg, &signing);
        let mut feed = xml.clone().into_bytes();
        feed.extend_from_slice(b"\n<!-- sparkle-signatures:\nedSignature: ");
        feed.extend_from_slice(
            BASE64
                .encode(signing.sign(xml.as_bytes()).to_bytes())
                .as_bytes(),
        );
        feed.extend_from_slice(format!("\nlength: {}\n-->\n", xml.len()).as_bytes());

        let signed = signed_part(&feed, &verifying).expect("valid feed signature");
        assert_eq!(signed, xml.as_bytes());

        let mut tampered = feed.clone();
        let pos = tampered.windows(5).position(|w| w == b"0.2.0").unwrap();
        tampered[pos] = b'9';
        assert!(signed_part(&tampered, &verifying).is_none());

        let other = SigningKey::from_bytes(&[9u8; 32]).verifying_key();
        assert!(signed_part(&feed, &other).is_none());
        assert!(signed_part(b"unsigned xml", &verifying).is_none());
    }

    #[test]
    fn parses_signed_appcast_and_verifies_package() {
        let (signing, verifying) = test_keypair();
        let pkg = b"hello lumen update";
        let xml = sample_feed("0.2.0", pkg, &signing);
        let item = newest_for_installer(&xml, "macos", "aarch64", None, Some("13.0"))
            .expect("item for macOS aarch64");
        assert_eq!(item.version, "0.2.0");
        assert_eq!(item.length, pkg.len() as u64);
        assert_eq!(item.notes, "修复 & 优化");
        assert!(verify(&item, pkg, &verifying).is_ok());
        assert!(verify(&item, b"tampered bytes", &verifying).is_err());
        assert!(newest_for_installer(&xml, "macos", "x86_64", None, None).is_none());
        assert!(newest_for_installer(&xml, "windows", "x86_64", None, None).is_none());
        assert!(newest_for_installer(&xml, "macos", "aarch64", Some("nsis"), None).is_none());
    }

    #[test]
    fn filters_minimum_system_version() {
        let (signing, _verifying) = test_keypair();
        let xml = sample_feed("0.3.0", b"abc", &signing).replace(
            "<enclosure",
            "<sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>\n      <enclosure",
        );
        assert!(newest_for_installer(&xml, "macos", "aarch64", None, Some("13.3")).is_none());
        assert!(newest_for_installer(&xml, "macos", "aarch64", None, Some("14.0.1")).is_some());
    }

    #[test]
    fn misc_helpers_behave() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(50, 200), 25);
        assert_eq!(percent(500, 100), 100);
        assert!(openable_url("https://github.com/lscho/lumen/releases"));
        assert!(openable_url("http://example.test"));
        assert!(!openable_url("file:///etc/passwd"));
        assert!(!openable_url("javascript:alert(1)"));
    }

    #[test]
    fn reads_last_error_and_removes_log() {
        let dir = std::env::temp_dir().join(format!("lumen-update-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("install-error.log"),
            "\u{feff}\n安装失败摘要\n详细堆栈\n",
        )
        .unwrap();
        assert_eq!(take_last_error_in(&dir).as_deref(), Some("安装失败摘要"));
        assert!(!dir.join("install-error.log").exists());
        assert!(take_last_error_in(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// 与 Node `scripts/sign_updates.mjs` 生成的真实签名清单做跨语言验签（设置环境变量时运行）。
    #[test]
    fn verifies_node_signed_fixtures_when_provided() {
        let Ok(dir) = std::env::var("LUMEN_NODE_FIXTURE_DIR") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let pub_b64 = fs::read_to_string(dir.join("public-key.txt")).unwrap();
        let key = public_key(&pub_b64).expect("valid fixture public key");
        for platform in [
            "macos-aarch64",
            "macos-x86_64",
            "windows-x86_64",
            "linux-x86_64",
        ] {
            let feed_bytes = fs::read(dir.join(format!("appcast-{platform}.xml"))).unwrap();
            let signed =
                signed_part(&feed_bytes, &key).expect("node-signed feed must verify in Rust");
            let xml = std::str::from_utf8(signed).unwrap();
            let os = platform.split('-').next().unwrap();
            let arch = platform.split('-').nth(1).unwrap();
            let installer = match os {
                "macos" => Some("app"),
                "windows" => Some("nsis"),
                _ => Some("appimage"),
            };
            let item = newest_for_installer(xml, os, arch, installer, None).unwrap();
            let pkg = fs::read(dir.join(item.url.rsplit('/').next().unwrap())).unwrap();
            verify(&item, &pkg, &key).expect("node-signed package must verify in Rust");
        }
    }
}
