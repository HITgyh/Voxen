//! Windows startup registration via the per-user Run key
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//!
//! No service, scheduled task, or background helper is installed. Disabling
//! removes the value cleanly. Recording is never auto-started by launch.

use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub const STARTUP_VALUE_NAME: &str = "Voxen";
pub const STARTUP_REGISTRY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartupStatus {
    pub registered: bool,
    pub matches_current_executable: bool,
    pub executable_path: String,
    pub registered_command: Option<String>,
    pub value_name: String,
    pub registry_path: String,
}

/// Format the command stored in the Run value. The executable path is always
/// quoted so spaces in install paths work correctly.
pub fn format_startup_command(executable: &str) -> String {
    let trimmed = executable.trim();
    format!("\"{trimmed}\"")
}

/// Extract the executable path from a stored Run command (quoted or bare).
pub fn executable_from_command(command: &str) -> String {
    let trimmed = command.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
        return rest.to_string();
    }
    trimmed.to_string()
}

fn same_executable_path(a: &str, b: &str) -> bool {
    let norm = |value: &str| value.trim().replace('/', "\\").to_lowercase();
    !a.trim().is_empty() && norm(a) == norm(b)
}

fn current_executable() -> Result<String, AppError> {
    std::env::current_exe()
        .map(|path| path.to_string_lossy().to_string())
        .map_err(|error| AppError::io("Could not resolve the Voxen executable path", error))
}

fn status_from_command(
    executable_path: String,
    registered_command: Option<String>,
) -> StartupStatus {
    let matches_current_executable = registered_command
        .as_deref()
        .map(executable_from_command)
        .map(|stored| same_executable_path(&stored, &executable_path))
        .unwrap_or(false);
    StartupStatus {
        registered: registered_command.is_some(),
        matches_current_executable,
        executable_path,
        registered_command,
        value_name: STARTUP_VALUE_NAME.to_string(),
        registry_path: format!(r"HKCU\{STARTUP_REGISTRY_PATH}"),
    }
}

#[cfg(target_os = "windows")]
mod win {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY,
        REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };

    use super::STARTUP_REGISTRY_PATH;
    use crate::error::AppError;

    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn win32_error(context: &str, code: u32) -> AppError {
        AppError::io(context, std::io::Error::from_raw_os_error(code as i32))
    }

    fn wide_null(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn read_run_value(value_name: &str) -> Result<Option<String>, AppError> {
        let subkey = wide_null(STARTUP_REGISTRY_PATH);
        let mut key = HKEY::default();
        let result = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                &mut key,
            )
        };
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if result.0 != ERROR_SUCCESS.0 {
            return Err(win32_error(
                "Could not open the Windows startup registry key",
                result.0,
            ));
        }
        let _guard = KeyGuard(key);
        let name = wide_null(value_name);
        let mut value_type = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let result = unsafe {
            RegQueryValueExW(
                key,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut value_type),
                None,
                Some(&mut size),
            )
        };
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if result.0 != ERROR_SUCCESS.0 {
            return Err(win32_error(
                "Could not read the Windows startup registry value",
                result.0,
            ));
        }
        if value_type != REG_SZ || size == 0 {
            return Ok(None);
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        let mut byte_len = size;
        let result = unsafe {
            RegQueryValueExW(
                key,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut value_type),
                Some(buffer.as_mut_ptr() as *mut u8),
                Some(&mut byte_len),
            )
        };
        if result.0 != ERROR_SUCCESS.0 {
            return Err(win32_error(
                "Could not read the Windows startup registry value",
                result.0,
            ));
        }
        let chars = (byte_len as usize) / 2;
        let slice = &buffer[..chars.min(buffer.len())];
        let end = slice.iter().position(|c| *c == 0).unwrap_or(slice.len());
        Ok(Some(String::from_utf16_lossy(&slice[..end])))
    }

    pub fn write_run_value(value_name: &str, command: Option<&str>) -> Result<(), AppError> {
        let subkey = wide_null(STARTUP_REGISTRY_PATH);
        let mut key = HKEY::default();
        let result = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                None,
                &mut key,
                None,
            )
        };
        if result.0 != ERROR_SUCCESS.0 {
            return Err(win32_error(
                "Could not open the Windows startup registry key for writing",
                result.0,
            ));
        }
        let _guard = KeyGuard(key);
        let name = wide_null(value_name);
        match command {
            Some(command) => {
                let data = wide_null(command);
                let bytes = unsafe {
                    std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2)
                };
                let result = unsafe {
                    RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes))
                };
                if result.0 != ERROR_SUCCESS.0 {
                    return Err(win32_error(
                        "Could not write the Windows startup registry value",
                        result.0,
                    ));
                }
            }
            None => {
                let result = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
                if result != ERROR_FILE_NOT_FOUND && result.0 != ERROR_SUCCESS.0 {
                    return Err(win32_error(
                        "Could not remove the Windows startup registry value",
                        result.0,
                    ));
                }
            }
        }
        Ok(())
    }
}

pub fn read_startup_command_for(value_name: &str) -> Result<Option<String>, AppError> {
    #[cfg(target_os = "windows")]
    {
        win::read_run_value(value_name)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = value_name;
        Err(AppError::unsupported(
            "Start with Windows is only implemented on Windows.",
        ))
    }
}

fn write_startup_command_for(value_name: &str, command: Option<&str>) -> Result<(), AppError> {
    #[cfg(target_os = "windows")]
    {
        win::write_run_value(value_name, command)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (value_name, command);
        Err(AppError::unsupported(
            "Start with Windows is only implemented on Windows.",
        ))
    }
}

pub fn startup_status_for(value_name: &str) -> Result<StartupStatus, AppError> {
    let executable = current_executable()?;
    let command = read_startup_command_for(value_name)?;
    Ok(status_from_command(executable, command))
}

pub fn get_startup_status() -> StartupStatus {
    match startup_status_for(STARTUP_VALUE_NAME) {
        Ok(status) => status,
        Err(error) => {
            let executable = std::env::current_exe()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            StartupStatus {
                registered: false,
                matches_current_executable: false,
                executable_path: executable,
                registered_command: None,
                value_name: STARTUP_VALUE_NAME.to_string(),
                registry_path: format!(r"HKCU\{STARTUP_REGISTRY_PATH}"),
            }
            .tap_error(&error)
        }
    }
}

trait TapError {
    fn tap_error(self, error: &AppError) -> Self;
}

impl TapError for StartupStatus {
    fn tap_error(self, error: &AppError) -> Self {
        eprintln!("[voxen] startup status read failed: {error}");
        self
    }
}

pub fn set_start_with_windows(enabled: bool) -> Result<StartupStatus, AppError> {
    let executable = current_executable()?;
    if enabled {
        let command = format_startup_command(&executable);
        write_startup_command_for(STARTUP_VALUE_NAME, Some(&command))?;
    } else {
        write_startup_command_for(STARTUP_VALUE_NAME, None)?;
    }
    let command = read_startup_command_for(STARTUP_VALUE_NAME)?;
    Ok(status_from_command(executable, command))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_formatting_handles_spaces_and_quotes() {
        assert_eq!(
            format_startup_command(r"C:\Program Files\Voxen\voxen.exe"),
            r#""C:\Program Files\Voxen\voxen.exe""#
        );
        assert_eq!(
            executable_from_command(r#""C:\Program Files\Voxen\voxen.exe" --flag"#),
            r"C:\Program Files\Voxen\voxen.exe"
        );
        assert_eq!(
            executable_from_command("C:\\Voxen\\voxen.exe"),
            "C:\\Voxen\\voxen.exe"
        );

        let status = status_from_command(
            r"C:\Program Files\Voxen\voxen.exe".to_string(),
            Some(r#""c:/program files/voxen/voxen.exe""#.to_string()),
        );
        assert!(status.registered);
        assert!(status.matches_current_executable);
        let stale = status_from_command(
            r"C:\New\voxen.exe".to_string(),
            Some(r#""C:\Old\voxen.exe""#.to_string()),
        );
        assert!(stale.registered);
        assert!(!stale.matches_current_executable);
        let absent = status_from_command("C:\\Voxen\\voxen.exe".to_string(), None);
        assert!(!absent.registered);
        assert!(!absent.matches_current_executable);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn startup_registry_round_trip_uses_unique_test_value_and_cleans_up() {
        let value_name = format!("VoxenPhase6Test-{}", std::process::id());
        let _ = write_startup_command_for(&value_name, None);
        assert_eq!(
            read_startup_command_for(&value_name).expect("initial read"),
            None
        );

        let command = format_startup_command(r"C:\Test Path\Voxen.exe");
        write_startup_command_for(&value_name, Some(&command)).expect("write");
        assert_eq!(
            read_startup_command_for(&value_name).expect("read after write"),
            Some(command.clone())
        );

        // Idempotent delete and cleanup.
        write_startup_command_for(&value_name, None).expect("delete");
        assert_eq!(
            read_startup_command_for(&value_name).expect("read after delete"),
            None
        );
        write_startup_command_for(&value_name, None).expect("delete missing is ok");
    }
}
