use std::path::PathBuf;
use std::fs;

pub fn sandbox_root_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let mut path = PathBuf::from(local);
    path.push("OmniDesk");
    path.push("Sandboxes");
    let _ = fs::create_dir_all(&path);
    Some(path)
}

pub fn desktop_sandbox_dir(desktop_id: u32) -> Option<PathBuf> {
    let mut root = sandbox_root_dir()?;
    root.push(format!("Desktop_{desktop_id}"));
    Some(root)
}

pub fn ensure_desktop_sandbox(desktop_id: u32) -> Result<PathBuf, String> {
    let lang = crate::i18n::current_lang();
    let dir = desktop_sandbox_dir(desktop_id).ok_or_else(|| crate::i18n::err_sandbox_path(lang).to_string())?;
    let roaming = dir.join("Roaming");
    let local = dir.join("Local");
    let temp = dir.join("Temp");
    let userdata = dir.join("UserData");

    fs::create_dir_all(&roaming).map_err(|e| crate::i18n::err_sandbox_dir(lang, "Roaming", &e))?;
    fs::create_dir_all(&local).map_err(|e| crate::i18n::err_sandbox_dir(lang, "Local", &e))?;
    fs::create_dir_all(&temp).map_err(|e| crate::i18n::err_sandbox_dir(lang, "Temp", &e))?;
    fs::create_dir_all(&userdata).map_err(|e| crate::i18n::err_sandbox_dir(lang, "UserData", &e))?;

    Ok(dir)
}

pub fn wipe_desktop_sandbox(desktop_id: u32) -> Result<(), String> {
    if let Some(dir) = desktop_sandbox_dir(desktop_id) {
        if dir.exists() {
            // Delete all entries inside sandbox dir
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = fs::remove_dir_all(&path);
                    } else {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
    ensure_desktop_sandbox(desktop_id)?;
    Ok(())
}

/// Builds a UTF-16 environment block for CreateProcessW with CREATE_UNICODE_ENVIRONMENT
pub fn create_sandbox_env_block(desktop_id: u32) -> Option<Vec<u16>> {
    let sdir = ensure_desktop_sandbox(desktop_id).ok()?;
    let roaming = sdir.join("Roaming").to_string_lossy().to_string();
    let local = sdir.join("Local").to_string_lossy().to_string();
    let temp = sdir.join("Temp").to_string_lossy().to_string();

    let mut env_map = std::collections::BTreeMap::new();
    for (k, v) in std::env::vars() {
        env_map.insert(k, v);
    }

    // Override isolation directories
    env_map.insert("APPDATA".to_string(), roaming);
    env_map.insert("LOCALAPPDATA".to_string(), local);
    env_map.insert("TEMP".to_string(), temp.clone());
    env_map.insert("TMP".to_string(), temp);
    env_map.insert("OMNIDESK_SANDBOX".to_string(), desktop_id.to_string());

    let mut block = Vec::new();
    for (k, v) in env_map {
        let entry = format!("{k}={v}\0");
        block.extend(entry.encode_utf16());
    }
    block.push(0); // double null termination for environment block
    Some(block)
}

/// Injects multi-instance CLI flags for apps that look for exclusive locks or single-instance mutexes
pub fn wrap_process_args_for_sandbox(desktop_id: u32, exe_path: &str, raw_args: &str) -> String {
    let lower_exe = exe_path.to_lowercase();
    let sdir = match desktop_sandbox_dir(desktop_id) {
        Some(d) => d,
        None => return raw_args.to_string(),
    };

    let user_data_path = sdir.join("UserData").to_string_lossy().to_string();
    let cache_path = sdir.join("Local").join("Cache").to_string_lossy().to_string();

    let is_chromium = lower_exe.ends_with("chrome.exe")
        || lower_exe.ends_with("msedge.exe")
        || lower_exe.ends_with("brave.exe")
        || lower_exe.ends_with("vivaldi.exe")
        || lower_exe.ends_with("discord.exe")
        || lower_exe.ends_with("slack.exe")
        || lower_exe.ends_with("code.exe")
        || lower_exe.ends_with("obsidian.exe")
        || lower_exe.ends_with("spotify.exe");

    let is_telegram = lower_exe.ends_with("telegram.exe");
    let is_firefox = lower_exe.ends_with("firefox.exe");

    let mut final_args = raw_args.trim().to_string();

    if is_chromium && !final_args.contains("--user-data-dir") {
        if !final_args.is_empty() {
            final_args.push(' ');
        }
        final_args.push_str(&format!(
            "--user-data-dir=\"{}\" --disk-cache-dir=\"{}\"",
            user_data_path, cache_path
        ));
    } else if is_telegram && !final_args.contains("-many") {
        let tg_workdir = sdir.join("Roaming").join("Telegram Desktop").to_string_lossy().to_string();
        let _ = fs::create_dir_all(&tg_workdir);
        if !final_args.is_empty() {
            final_args.push(' ');
        }
        final_args.push_str(&format!("-many -workdir \"{}\"", tg_workdir));
    } else if is_firefox && !final_args.contains("-profile") {
        let ff_profile = sdir.join("Roaming").join("Mozilla").join("FirefoxProfile").to_string_lossy().to_string();
        let _ = fs::create_dir_all(&ff_profile);
        if !final_args.is_empty() {
            final_args.push(' ');
        }
        final_args.push_str(&format!("-no-remote -profile \"{}\"", ff_profile));
    }

    final_args
}

/// For Window Sandbox mode (where AppData, profile and documents stay on Main/Host),
/// we only add multi-instance flags if necessary to prevent the app from forwarding
/// its launch to Desktop 1, without redirecting its user data directory.
pub fn wrap_process_args_for_window_sandbox(_desktop_id: u32, exe_path: &str, raw_args: &str) -> String {
    let lower_exe = exe_path.to_lowercase();
    let is_telegram = lower_exe.ends_with("telegram.exe");
    let mut final_args = raw_args.trim().to_string();

    if is_telegram && !final_args.contains("-many") {
        if !final_args.is_empty() {
            final_args.push(' ');
        }
        final_args.push_str("-many");
    }

    final_args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wrap_process_args_chromium() {
        let args = wrap_process_args_for_sandbox(99, "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "");
        assert!(args.contains("--user-data-dir="));
        assert!(args.contains("--disk-cache-dir="));
        assert!(args.contains("Desktop_99"));
    }

    #[test]
    fn test_wrap_process_args_telegram() {
        let args = wrap_process_args_for_sandbox(99, "C:\\Users\\User\\AppData\\Roaming\\Telegram Desktop\\Telegram.exe", "");
        assert!(args.contains("-many"));
        assert!(args.contains("-workdir"));
        assert!(args.contains("Desktop_99"));
    }

    #[test]
    fn test_wrap_process_args_firefox() {
        let args = wrap_process_args_for_sandbox(99, "C:\\Program Files\\Mozilla Firefox\\firefox.exe", "");
        assert!(args.contains("-no-remote"));
        assert!(args.contains("-profile"));
        assert!(args.contains("Desktop_99"));
    }

    #[test]
    fn test_wrap_process_args_window_sandbox() {
        let args_tg = wrap_process_args_for_window_sandbox(2, "C:\\Users\\User\\AppData\\Roaming\\Telegram Desktop\\Telegram.exe", "");
        assert_eq!(args_tg, "-many");
        assert!(!args_tg.contains("-workdir"));

        let args_chrome = wrap_process_args_for_window_sandbox(2, "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "");
        assert_eq!(args_chrome, "");
        assert!(!args_chrome.contains("--user-data-dir"));
    }

    #[test]
    fn test_wrap_process_args_other() {
        let args = wrap_process_args_for_sandbox(99, "C:\\Windows\\notepad.exe", "test.txt");
        assert_eq!(args, "test.txt");
    }

    #[test]
    fn test_create_sandbox_env_block() {
        let block = create_sandbox_env_block(99).expect("Env block must be created");
        assert!(block.len() > 10);
        assert_eq!(block.last(), Some(&0u16));
        assert_eq!(block[block.len() - 2], 0u16);

        let decoded = String::from_utf16_lossy(&block);
        assert!(decoded.contains("OMNIDESK_SANDBOX=99"));
        assert!(decoded.contains("Desktop_99\\Roaming"));
        assert!(decoded.contains("Desktop_99\\Local"));
    }

    #[test]
    fn test_ensure_and_wipe_desktop_sandbox() {
        let dir = ensure_desktop_sandbox(99).expect("Sandbox 99 created");
        assert!(dir.join("Roaming").exists());
        assert!(dir.join("Local").exists());
        assert!(dir.join("Temp").exists());
        assert!(dir.join("UserData").exists());

        let dummy_file = dir.join("UserData").join("test_file.txt");
        fs::write(&dummy_file, "hello sandbox").unwrap();
        assert!(dummy_file.exists());

        wipe_desktop_sandbox(99).expect("Wipe successful");
        assert!(!dummy_file.exists());
        assert!(dir.join("UserData").exists());

        // Cleanup test sandbox 99
        let _ = fs::remove_dir_all(&dir);
    }
}
