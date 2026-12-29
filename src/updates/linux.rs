//! Linux：AppImage 运行时（环境变量 `APPIMAGE` 指向有效 `.AppImage` 文件）支持原地更新——
//! 下载到原文件旁的 `.update` 临时文件，核对长度和 Ed25519 签名后原子 `rename` 替换，退出时重启新 AppImage。
//! deb / 便携压缩包等安装返回 `None`，只提醒并引导到下载页（参考 Winc 的 `appimage.rs`）。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::VerifyingKey;

use super::{
    Item, cannot_write, download, sha256_hex, take_last_error_in, temp_update_dir, verify,
};

#[derive(Debug, Clone)]
pub struct Prepared {
    pub program: PathBuf,
    pub sha256: String,
}

pub fn installer_kind() -> Option<&'static str> {
    None
}

pub fn locate() -> Option<PathBuf> {
    let appimage = PathBuf::from(std::env::var_os("APPIMAGE")?);
    if !appimage.is_absolute() || !appimage.is_file() {
        return None;
    }
    let is_appimage_name = appimage
        .extension()
        .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("appimage"));
    if !is_appimage_name {
        return None;
    }
    // 防止子进程继承的 APPIMAGE 指向无关路径：当前可执行文件应位于 AppImage 挂载目录内或即该文件。
    let exe = std::env::current_exe().ok()?;
    let exe_text = exe.to_string_lossy();
    if !exe_text.contains(".mount_") && exe != appimage {
        return None;
    }
    Some(appimage)
}

pub fn take_last_error() -> Option<String> {
    take_last_error_in(&temp_update_dir())
}

pub fn prepare(
    item: &Item,
    appimage: &Path,
    key: &VerifyingKey,
    progress: &dyn Fn(u8),
) -> Result<Prepared, String> {
    let dir = appimage
        .parent()
        .ok_or_else(|| "无法定位 AppImage 所在目录".to_string())?;
    let name = appimage
        .file_name()
        .ok_or_else(|| "无法读取 AppImage 文件名".to_string())?;
    let part = dir.join(format!(".{}.update", name.to_string_lossy()));
    // 先建文件尽早发现目录不可写，不必下载完大包才发现失败。
    fs::File::create(&part).map_err(|e| cannot_write(dir, &e))?;
    let result = download(&item.url, &part, item.length, progress).and_then(|()| {
        let bytes = fs::read(&part).map_err(|e| format!("读取已下载 AppImage 失败：{e}"))?;
        verify(item, &bytes, key)?;
        let digest = sha256_hex(&bytes);
        let mode = fs::metadata(appimage).map_or(0o755, |m| m.permissions().mode()) | 0o755;
        fs::set_permissions(&part, fs::Permissions::from_mode(mode))
            .map_err(|e| format!("设置 AppImage 可执行权限失败：{e}"))?;
        fs::rename(&part, appimage).map_err(|e| format!("替换 AppImage 失败：{e}"))?;
        Ok(digest)
    });
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result.map(|digest| Prepared {
        program: appimage.to_path_buf(),
        sha256: digest,
    })
}

pub fn after_exit(prepared: &Prepared, relaunch: bool) {
    if !relaunch {
        return;
    }
    // 启动前复核一次磁盘上 AppImage 的 SHA-256，确保原子替换后没有被外部再次改写。
    if let Ok(current) = fs::read(&prepared.program)
        && sha256_hex(&current) != prepared.sha256
    {
        let _ = fs::create_dir_all(temp_update_dir());
        let _ = fs::write(
            temp_update_dir().join("install-error.log"),
            "AppImage 在重启前校验不一致，未启动新版本",
        );
        return;
    }
    let script = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; exec "$2""#;
    let spawned = Command::new("/bin/sh")
        .args(["-c", script, "lumen-update"])
        .arg(std::process::id().to_string())
        .arg(&prepared.program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    if let Err(error) = spawned {
        eprintln!("lumen: 无法重新启动新版本：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn appimage_prepare_replaces_and_keeps_executable_mode() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-linux-prepare-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let appimage = dir.join("Lumen.AppImage");
        fs::write(&appimage, b"old appimage").unwrap();
        fs::set_permissions(&appimage, fs::Permissions::from_mode(0o755)).unwrap();

        let payload = b"new signed appimage payload";
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let serve = payload.to_vec();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                serve.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            stream.write_all(&serve).unwrap();
        });
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let item = Item {
            version: "0.2.0".to_string(),
            url: format!("http://{addr}/Lumen.AppImage"),
            length: payload.len() as u64,
            signature: signing.sign(payload).to_bytes(),
            notes: String::new(),
        };
        let prepared = prepare(&item, &appimage, &signing.verifying_key(), &|_| {}).unwrap();
        server.join().unwrap();
        assert_eq!(fs::read(&appimage).unwrap(), payload);
        assert!(fs::metadata(&appimage).unwrap().permissions().mode() & 0o111 != 0);
        assert!(!dir.join(".Lumen.AppImage.update").exists());
        assert_eq!(prepared.program, appimage);
        assert!(!prepared.sha256.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
