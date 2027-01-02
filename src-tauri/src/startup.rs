//! Windows startup registration via the current-user Registry Run key
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).

#[cfg(windows)]
mod win_startup {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "AquaGemini";

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
        let subkey = to_wide_null(RUN_SUBKEY);
        let value_name = to_wide_null(VALUE_NAME);

        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("実行ファイルパスの取得に失敗しました: {e}"))?;

            let mut value_wide: Vec<u16> = Vec::new();
            value_wide.push(b'"' as u16);
            value_wide.extend(exe.as_os_str().encode_wide());
            value_wide.push(b'"' as u16);
            value_wide.push(0);

            let byte_len = (value_wide.len() * std::mem::size_of::<u16>()) as u32;

            let mut hkey: HKEY = std::ptr::null_mut();
            let create_status = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    subkey.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    std::ptr::null(),
                    &mut hkey,
                    std::ptr::null_mut(),
                )
            };
            if create_status != ERROR_SUCCESS {
                return Err(format!(
                    "スタートアップ設定レジストリキーの作成に失敗しました (code: {create_status})"
                ));
            }

            let set_status = unsafe {
                RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    value_wide.as_ptr() as *const u8,
                    byte_len,
                )
            };
            unsafe {
                RegCloseKey(hkey);
            }

            if set_status != ERROR_SUCCESS {
                return Err(format!(
                    "スタートアップ設定の登録に失敗しました (code: {set_status})"
                ));
            }
            Ok(())
        } else {
            let mut hkey: HKEY = std::ptr::null_mut();
            let open_status = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    subkey.as_ptr(),
                    0,
                    KEY_WRITE,
                    &mut hkey,
                )
            };
            if open_status == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if open_status != ERROR_SUCCESS {
                return Err(format!(
                    "スタートアップ設定レジストリキーのオープンに失敗しました (code: {open_status})"
                ));
            }

            let del_status = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
            unsafe {
                RegCloseKey(hkey);
            }

            if del_status == ERROR_SUCCESS || del_status == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!(
                    "スタートアップ設定の解除に失敗しました (code: {del_status})"
                ))
            }
        }
    }

    pub fn is_launch_at_startup_enabled() -> bool {
        let subkey = to_wide_null(RUN_SUBKEY);
        let value_name = to_wide_null(VALUE_NAME);

        let mut hkey: HKEY = std::ptr::null_mut();
        let open_status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if open_status != ERROR_SUCCESS {
            return false;
        }

        let mut value_type: u32 = 0;
        let mut data_len: u32 = 0;
        let query_status = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                std::ptr::null(),
                &mut value_type,
                std::ptr::null_mut(),
                &mut data_len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }

        query_status == ERROR_SUCCESS && value_type == REG_SZ && data_len > 2
    }
}

/// Registers or removes AquaGemini from Windows user startup (`HKCU\...\Run`).
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_startup::set_launch_at_startup(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

/// Returns `true` if AquaGemini is currently registered in `HKCU\...\Run`.
pub fn is_launch_at_startup_enabled() -> bool {
    #[cfg(windows)]
    {
        win_startup::is_launch_at_startup_enabled()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
