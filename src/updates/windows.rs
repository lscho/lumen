//! Windows：按主程序旁的 `lumen-installation` 标记区分安装版（`nsis`）和便携版。
//! 安装版下载 NSIS 安装包验签并记录 SHA-256，退出后交给独立 PowerShell 静默安装并重启；
//! 便携版返回 `None`，只提醒新版本并引导到下载页。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::VerifyingKey;

use super::{Item, download, sha256_hex, take_last_error_in, temp_update_dir, verify};

const MARKER_FILE: &str = "lumen-installation";

#[derive(Debug, Clone)]
pub struct Prepared {
    pub setup: PathBuf,
    pub sha256: String,
}

pub fn installer_kind() -> Option<&'static str> {
    current_kind().map(|kind| kind.name())
}

#[derive(Clone, Copy)]
enum Kind {
    Nsis,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Nsis => "nsis",
        }
    }
}

fn kind_at(exe: &Path) -> Option<Kind> {
    let marker = fs::read_to_string(exe.parent()?.join(MARKER_FILE)).ok()?;
    match marker.trim() {
        "nsis" => Some(Kind::Nsis),
        _ => None,
    }
}

fn current_kind() -> Option<Kind> {
    kind_at(&std::env::current_exe().ok()?)
}

pub fn locate() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .filter(|exe| kind_at(exe).is_some())
}

pub fn take_last_error() -> Option<String> {
    take_last_error_in(&temp_update_dir())
}

pub fn prepare(
    item: &Item,
    _exe: &Path,
    key: &VerifyingKey,
    progress: &dyn Fn(u8),
) -> Result<Prepared, String> {
    let dir = temp_update_dir();
    prepare_in(&dir, item, key, progress)
}

fn prepare_in(
    dir: &Path,
    item: &Item,
    key: &VerifyingKey,
    progress: &dyn Fn(u8),
) -> Result<Prepared, String> {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| super::cannot_write(dir, &e))?;
    let setup = dir.join("lumen-setup.exe");
    let result = download(&item.url, &setup, item.length, progress).and_then(|()| {
        let bytes = fs::read(&setup).map_err(|e| format!("读取已下载安装包失败：{e}"))?;
        verify(item, &bytes, key)?;
        Ok(sha256_hex(&bytes))
    });
    match result {
        Ok(digest) => Ok(Prepared {
            setup,
            sha256: digest,
        }),
        Err(error) => {
            let _ = fs::remove_dir_all(dir);
            Err(error)
        }
    }
}

pub(crate) fn system_powershell() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = PathBuf::from(root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("powershell.exe")
}

pub fn after_exit(prepared: &Prepared, relaunch: bool) {
    let result = (|| -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Prepared 只由本进程验签通过后构造并驻留内存；PowerShell 持文件锁再比对一次摘要。
        let digest = prepared.sha256.clone();

        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new(system_powershell())
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(include_str!("installer/update.ps1"))
            .env("LUMEN_UPDATE_PARENT", std::process::id().to_string())
            .env("LUMEN_UPDATE_SETUP", &prepared.setup)
            .env("LUMEN_UPDATE_SHA256", digest)
            .env("LUMEN_UPDATE_EXE", &exe)
            .env("LUMEN_UPDATE_RELAUNCH", if relaunch { "1" } else { "0" })
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动更新安装进程：{e}"))?;
        Ok(())
    })();
    if let Err(error) = result {
        let log = temp_update_dir().join("install-error.log");
        let _ = fs::write(&log, &error);
        eprintln!("lumen: 无法运行安装包：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_distinguishes_nsis_from_portable() {
        let dir = std::env::temp_dir().join(format!("lumen-win-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Lumen.exe");
        assert!(kind_at(&exe).is_none());
        fs::write(dir.join(MARKER_FILE), "nsis\n").unwrap();
        assert!(matches!(kind_at(&exe), Some(Kind::Nsis)));
        assert_eq!(installer_kind(), None); // 测试进程旁的标记不受影响的反向检查在下方做
        fs::write(dir.join(MARKER_FILE), "portable").unwrap();
        assert!(kind_at(&exe).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
