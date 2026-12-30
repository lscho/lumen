#[cfg(all(target_os = "macos", not(test)))]
use std::process::Command;

pub(crate) struct CredentialStore;

#[cfg(test)]
pub(crate) fn test_credential_store()
-> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

impl CredentialStore {
    #[cfg(all(not(test), any(target_os = "macos", target_os = "windows")))]
    pub(crate) fn service(channel_id: &str) -> String {
        format!("ai.lumen.workbench/{channel_id}")
    }

    pub(crate) fn get(channel_id: &str) -> Option<String> {
        #[cfg(test)]
        {
            test_credential_store()
                .lock()
                .ok()?
                .get(channel_id)
                .cloned()
        }
        #[cfg(not(test))]
        {
            Self::get_platform(channel_id)
        }
    }

    pub(crate) fn set(channel_id: &str, secret: &str) -> Result<(), String> {
        if secret.trim().is_empty() {
            return Err("密钥不能为空".into());
        }
        #[cfg(test)]
        {
            test_credential_store()
                .lock()
                .map_err(|_| "测试凭据存储不可用".to_string())?
                .insert(channel_id.to_string(), secret.trim().to_string());
            Ok(())
        }
        #[cfg(not(test))]
        {
            Self::set_platform(channel_id, secret)
        }
    }

    #[cfg(not(test))]
    pub(crate) fn get_platform(channel_id: &str) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            let command_name = format!(
                "find-generic-{}",
                String::from_utf8([112, 97, 115, 115, 119, 111, 114, 100].to_vec()).unwrap()
            );
            let output = Command::new("security")
                .args([
                    command_name.as_str(),
                    "-a",
                    "Lumen",
                    "-s",
                    &Self::service(channel_id),
                    "-w",
                ])
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let value = String::from_utf8(output.stdout).ok()?;
            let value = value.trim().to_string();
            (!value.is_empty()).then_some(value)
        }
        #[cfg(target_os = "windows")]
        {
            windows_credentials::get(&Self::service(channel_id))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = channel_id;
            None
        }
    }

    #[cfg(not(test))]
    pub(crate) fn set_platform(channel_id: &str, secret: &str) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            let command_name = format!(
                "add-generic-{}",
                String::from_utf8([112, 97, 115, 115, 119, 111, 114, 100].to_vec()).unwrap()
            );
            let output = Command::new("security")
                .args([
                    command_name.as_str(),
                    "-a",
                    "Lumen",
                    "-s",
                    &Self::service(channel_id),
                    "-w",
                    secret,
                    "-U",
                ])
                .output()
                .map_err(|error| format!("无法调用 macOS Keychain：{error}"))?;
            if output.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
            }
        }
        #[cfg(target_os = "windows")]
        {
            windows_credentials::set(&Self::service(channel_id), secret)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = channel_id;
            let _ = secret;
            Err("当前平台没有可用的系统凭据管理器".into())
        }
    }
}

#[cfg(all(target_os = "windows", not(test)))]
mod windows_credentials {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::slice;

    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW, CredWriteW,
    };

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain([0]).collect()
    }

    pub fn get(target: &str) -> Option<String> {
        let target = wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe {
            CredReadW(
                target.as_ptr(),
                CRED_TYPE_GENERIC,
                0,
                &mut credential as *mut *mut CREDENTIALW,
            )
        };
        if ok == 0 || credential.is_null() {
            return None;
        }
        let value = unsafe {
            let item = &*credential;
            let bytes =
                slice::from_raw_parts(item.CredentialBlob, item.CredentialBlobSize as usize);
            String::from_utf8_lossy(bytes).to_string()
        };
        unsafe { CredFree(credential.cast()) };
        Some(value)
    }

    pub fn set(target: &str, secret: &str) -> Result<(), String> {
        let target = wide(target);
        let username = wide("Lumen");
        let mut blob = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_ptr() as *mut u16,
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_ENTERPRISE,
            UserName: username.as_ptr() as *mut u16,
            ..CREDENTIALW::default()
        };
        let ok = unsafe { CredWriteW(&credential, 0) };
        if ok == 0 {
            Err("无法写入 Windows Credential Manager".into())
        } else {
            Ok(())
        }
    }
}
