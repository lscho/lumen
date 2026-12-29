//! macOS：下载经 Ed25519 验签的 `.app` ZIP，用 `ditto` 解压到目标 `.app` 同级目录（保证同卷
//! `rename` 原子替换），核对版本与 `codesign` 后，在应用退出时用独立 shell 备份-替换-按需重启。
//! 从磁盘映像（`/Volumes`）、构建目录（`target`）或只读位置运行时只提醒不原地替换。

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::VerifyingKey;

use super::{
    Item, cannot_write, download, sha256_hex, take_last_error_in, temp_update_dir, verify,
};

const BUNDLE_ID: &str = "ai.lumen.workbench";

#[derive(Debug, Clone)]
pub struct Prepared {
    pub work_dir: PathBuf,
    pub staged_app: PathBuf,
    pub target_app: PathBuf,
    pub binary_sha256: String,
}

pub fn installer_kind() -> Option<&'static str> {
    None
}

pub fn locate() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    locate_for_exe(&exe)
}

fn locate_for_exe(exe: &Path) -> Option<PathBuf> {
    let bundle = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|ext| ext == "app"))?;
    if !bundle.join("Contents/Info.plist").is_file() {
        return None;
    }
    let text = bundle.to_string_lossy();
    if text.starts_with("/Volumes/") || text.starts_with("/System/") {
        return None;
    }
    if exe.components().any(|c| c.as_os_str() == "target") {
        return None;
    }
    let parent = bundle.parent()?;
    if !dir_writable(parent) {
        return None;
    }
    if fs::metadata(bundle)
        .map(|m| m.permissions().readonly())
        .unwrap_or(true)
    {
        return None;
    }
    Some(bundle.to_path_buf())
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".lumen-write-probe-{}", std::process::id()));
    match fs::File::create(&probe) {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn take_last_error() -> Option<String> {
    take_last_error_in(&temp_update_dir())
}

pub fn prepare(
    item: &Item,
    target: &Path,
    key: &VerifyingKey,
    progress: &dyn Fn(u8),
) -> Result<Prepared, String> {
    prepare_in(&temp_update_dir(), item, target, key, progress)
}

fn prepare_in(
    temp_root: &Path,
    item: &Item,
    target: &Path,
    key: &VerifyingKey,
    progress: &dyn Fn(u8),
) -> Result<Prepared, String> {
    let parent = target
        .parent()
        .ok_or_else(|| "无法定位应用所在目录".to_string())?;
    let unique = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let work_dir = parent.join(format!(".lumen-update-{unique}"));
    let download_dir = temp_root.join(format!("pkg-{unique}"));
    let result = (|| -> Result<Prepared, String> {
        fs::create_dir_all(&work_dir).map_err(|e| cannot_write(&work_dir, &e))?;
        fs::create_dir_all(&download_dir).map_err(|e| cannot_write(&download_dir, &e))?;
        let zip = download_dir.join("Lumen-update.zip");
        download(&item.url, &zip, item.length, progress)?;
        let bytes = fs::read(&zip).map_err(|e| format!("读取已下载更新包失败：{e}"))?;
        verify(item, &bytes, key)?;

        let output = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(&work_dir)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("无法运行 ditto 解压更新包：{e}"))?;
        if !output.status.success() {
            return Err(format!(
                "解压更新包失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let _ = fs::remove_file(&zip);

        let staged_app = find_app_bundle(&work_dir)?;
        if !staged_app.join("Contents/MacOS/Lumen").is_file() {
            return Err("更新包内缺少 Contents/MacOS/Lumen 可执行文件".to_string());
        }
        let plist = fs::read_to_string(staged_app.join("Contents/Info.plist"))
            .map_err(|e| format!("读取更新包 Info.plist 失败：{e}"))?;
        let bundle_id = plist_string(&plist, "CFBundleIdentifier").unwrap_or_default();
        if bundle_id != BUNDLE_ID {
            return Err(format!("更新包应用标识不符（{bundle_id}）"));
        }
        let bundle_version = plist_string(&plist, "CFBundleShortVersionString").unwrap_or_default();
        if bundle_version != item.version {
            return Err(format!(
                "更新包内部版本 {bundle_version} 与更新源 {} 不一致",
                item.version
            ));
        }

        let verify_out = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&staged_app)
            .output()
            .map_err(|e| format!("无法运行 codesign 校验更新包：{e}"))?;
        if !verify_out.status.success() {
            return Err(format!(
                "更新包代码签名无效：{}",
                String::from_utf8_lossy(&verify_out.stderr).trim()
            ));
        }

        let binary_sha256 = sha256_hex(
            &fs::read(staged_app.join("Contents/MacOS/Lumen"))
                .map_err(|e| format!("读取更新包主程序失败：{e}"))?,
        );
        let _ = fs::remove_dir_all(&download_dir);
        Ok(Prepared {
            work_dir: work_dir.clone(),
            staged_app,
            target_app: target.to_path_buf(),
            binary_sha256,
        })
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&work_dir);
        let _ = fs::remove_dir_all(&download_dir);
    }
    result
}

fn find_app_bundle(dir: &Path) -> Result<PathBuf, String> {
    let direct = dir.join("Lumen.app");
    if direct.is_dir() {
        return Ok(direct);
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("读取解压目录失败：{e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.extension().is_some_and(|ext| ext == "app") {
            return Ok(path);
        }
    }
    Err("解压后的更新包中未找到 Lumen.app".to_string())
}

fn plist_string(plist: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = plist.find(&needle)? + needle.len();
    let rest = &plist[start..];
    let value_start = rest.find("<string>")? + "<string>".len();
    let value_end = value_start + rest[value_start..].find("</string>")?;
    Some(rest[value_start..value_end].trim().to_string())
}

/// 退出后执行：`$1` PID、`$2` 下载工作目录、`$3` 旧 .app、`$4` 新 .app、`$5` 二进制 SHA-256、`$6` 是否重启、`$7` 错误日志路径。
const AFTER_EXIT_SCRIPT: &str = r#"
set -u
PID="$1"; WORK="$2"; TARGET="$3"; STAGED="$4"; EXPECT="$5"; RELAUNCH="$6"; LOG="$7"
BACKUP="$(/usr/bin/dirname "$TARGET")/.Lumen.app.lumen-backup.$$"
restore_fail() {
  MSG="$1"
  if [ -n "${BACKUP:-}" ] && [ -d "$BACKUP" ] && [ ! -e "$TARGET" ]; then
    /bin/mv "$BACKUP" "$TARGET" 2>/dev/null || true
  fi
  /usr/bin/printf '%s\n' "$MSG" > "$LOG" 2>/dev/null || true
  if [ "$RELAUNCH" = "1" ] && [ -d "$TARGET" ]; then
    /usr/bin/open -n "$TARGET" 2>/dev/null || true
  fi
  exit 1
}
COUNT=0
while kill -0 "$PID" 2>/dev/null; do
  COUNT=$((COUNT + 1))
  if [ "$COUNT" -gt 150 ]; then
    /usr/bin/printf '%s\n' "等待应用退出超时，未执行更新" > "$LOG" 2>/dev/null || true
    exit 1
  fi
  sleep 0.2
done
[ -d "$STAGED" ] || restore_fail "未找到已校验的新版本应用包"
ACTUAL=$(/usr/bin/shasum -a 256 "$STAGED/Contents/MacOS/Lumen" 2>/dev/null | /usr/bin/awk '{print $1}')
[ "$ACTUAL" = "$EXPECT" ] || restore_fail "更新包内容在替换前发生变化，已取消更新"
/usr/bin/codesign --verify --deep --strict "$STAGED" 2>/dev/null || restore_fail "新版本应用代码签名校验失败"
/bin/rm -rf "$BACKUP"
/bin/mv "$TARGET" "$BACKUP" || restore_fail "无法移动当前应用（目录权限不足），未执行更新"
if /bin/mv "$STAGED" "$TARGET"; then
  /bin/rm -rf "$BACKUP"
  if [ -x /usr/bin/xattr ]; then /usr/bin/xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null || true; fi
  /bin/rm -rf "$WORK"
  if [ "$RELAUNCH" = "1" ]; then
    /usr/bin/open -n "$TARGET" 2>/dev/null || "$TARGET/Contents/MacOS/Lumen" >/dev/null 2>&1 &
  fi
  exit 0
else
  restore_fail "替换应用失败，正在恢复原版本"
fi
"#;

pub fn after_exit(prepared: &Prepared, relaunch: bool) {
    let log = temp_update_dir().join("install-error.log");
    if let Some(parent) = log.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let spawned = Command::new("/bin/sh")
        .args(["-c", AFTER_EXIT_SCRIPT, "lumen-update"])
        .arg(std::process::id().to_string())
        .arg(&prepared.work_dir)
        .arg(&prepared.target_app)
        .arg(&prepared.staged_app)
        .arg(&prepared.binary_sha256)
        .arg(if relaunch { "1" } else { "0" })
        .arg(&log)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    if let Err(error) = spawned {
        eprintln!("lumen: 无法启动更新安装进程：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plist_values() {
        let plist = "<dict><key>CFBundleShortVersionString</key><string>0.2.0</string></dict>";
        assert_eq!(
            plist_string(plist, "CFBundleShortVersionString").as_deref(),
            Some("0.2.0")
        );
        assert_eq!(plist_string(plist, "Missing"), None);
    }

    #[test]
    fn prepare_verifies_extracts_and_checks_real_app_bundle() {
        let root = std::env::temp_dir().join(format!(
            "lumen-macos-prepare-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        let install_dir = root.join("install");
        let target_app = install_dir.join("Lumen.app");
        fs::create_dir_all(target_app.join("Contents/MacOS")).unwrap();
        fs::write(
            target_app.join("Contents/Info.plist"),
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>ai.lumen.workbench</string><key>CFBundleShortVersionString</key><string>0.1.0</string></dict></plist>",
        )
        .unwrap();
        fs::write(target_app.join("Contents/MacOS/Lumen"), b"old binary").unwrap();

        // Build a fake v0.2.0 Lumen.app bundle and ad-hoc sign it.
        let src_dir = root.join("src");
        let new_app = src_dir.join("Lumen.app");
        fs::create_dir_all(new_app.join("Contents/MacOS")).unwrap();
        fs::write(
            new_app.join("Contents/Info.plist"),
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>ai.lumen.workbench</string><key>CFBundleShortVersionString</key><string>0.2.0</string></dict></plist>",
        )
        .unwrap();
        fs::write(
            new_app.join("Contents/MacOS/Lumen"),
            b"new lumen binary payload",
        )
        .unwrap();
        let cs = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&new_app)
            .output()
            .unwrap();
        assert!(cs.status.success(), "ad-hoc codesign: {:?}", cs);

        let zip = root.join("Lumen-0.2.0-macos-arm64.zip");
        let ditto = Command::new("/usr/bin/ditto")
            .args(["--keepParent", "--norsrc", "-c", "-k"])
            .arg(&new_app)
            .arg(&zip)
            .output()
            .unwrap();
        assert!(ditto.status.success(), "ditto zip");

        use ed25519_dalek::{Signer, SigningKey};
        let signing = SigningKey::from_bytes(&[42u8; 32]);
        let bytes = fs::read(&zip).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let serve_bytes = bytes.clone();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                serve_bytes.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            stream.write_all(&serve_bytes).unwrap();
        });
        let item = Item {
            version: "0.2.0".to_string(),
            url: format!("http://{addr}/update.zip"),
            length: bytes.len() as u64,
            signature: signing.sign(&bytes).to_bytes(),
            notes: String::new(),
        };
        let prepared = prepare_in(
            &root.join("tmp"),
            &item,
            &target_app,
            &signing.verifying_key(),
            &|_| {},
        )
        .expect("prepare signed macOS app update");
        server.join().unwrap();
        assert_eq!(
            fs::read(prepared.staged_app.join("Contents/MacOS/Lumen")).unwrap(),
            b"new lumen binary payload"
        );
        assert_eq!(prepared.target_app, target_app);
        assert!(!prepared.binary_sha256.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
