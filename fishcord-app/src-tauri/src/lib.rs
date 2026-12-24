//! The Rust half of the desktop app. The UI is the React app; Rust only does what a webview can't:
//! talk to the OS credential vault (for the login token) and provide plugins (settings file,
//! themes folder access, opening folders). Everything else, including HTTP and the WebSocket,
//! happens in the webview exactly as it would in a browser.

const SERVICE: &str = "fishcord";

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod vault {
    use super::SERVICE;
    use keyring::{Entry, Error};

    fn entry(account: &str) -> Result<Entry, String> {
        Entry::new(SERVICE, account).map_err(|e| e.to_string())
    }

    pub fn get(account: &str) -> Result<Option<String>, String> {
        match entry(account)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set(account: &str, value: &str) -> Result<(), String> {
        entry(account)?.set_password(value).map_err(|e| e.to_string())
    }

    pub fn delete(account: &str) -> Result<(), String> {
        match entry(account)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

// Android / iOS: no `keyring` there. Fill this in when you get to mobile (Android Keystore).
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod vault {
    pub fn get(_: &str) -> Result<Option<String>, String> {
        Err("secure storage isn't implemented on this platform yet".into())
    }
    pub fn set(_: &str, _: &str) -> Result<(), String> {
        Err("secure storage isn't implemented on this platform yet".into())
    }
    pub fn delete(_: &str) -> Result<(), String> {
        Err("secure storage isn't implemented on this platform yet".into())
    }
}

#[tauri::command]
fn secret_get(account: String) -> Result<Option<String>, String> {
    vault::get(&account)
}

#[tauri::command]
fn secret_set(account: String, value: String) -> Result<(), String> {
    vault::set(&account, &value)
}

#[tauri::command]
fn secret_delete(account: String) -> Result<(), String> {
    vault::delete(&account)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![secret_get, secret_set, secret_delete])
        .run(tauri::generate_context!())
        .expect("error while running fishcord");
}
