use crate::error::{msg, AppError, AppResult};
use crate::i18n::tr;

const SERVICE: &str = "app.midnight";

fn unavailable(e: impl std::fmt::Display) -> AppError {
    msg(tr!(
        "The secure storage of the system is not available: {e}",
        "Der sichere Speicher des Systems ist nicht verfügbar: {e}"
    ))
}

pub fn read(key: &str) -> AppResult<Option<String>> {
    store::get(SERVICE, key).map_err(unavailable)
}

pub fn write(key: &str, value: &str) -> AppResult<()> {
    store::set(SERVICE, key, value).map_err(unavailable)
}

#[cfg(not(test))]
mod store {
    use keyring_core::{Entry, Error};
    use std::sync::OnceLock;

    fn ready() -> Result<(), String> {
        static READY: OnceLock<()> = OnceLock::new();
        if READY.get().is_some() {
            return Ok(());
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let store = apple_native_keyring_store::keychain::Store::new();
        #[cfg(target_os = "windows")]
        let store = windows_native_keyring_store::Store::new();
        #[cfg(target_os = "android")]
        let store = android_native_keyring_store::Store::new();
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        let store = zbus_secret_service_keyring_store::Store::new();
        keyring_core::set_default_store(store.map_err(|e| e.to_string())?);
        let _ = READY.set(());
        Ok(())
    }

    pub fn get(service: &str, key: &str) -> Result<Option<String>, String> {
        ready()?;
        match Entry::new(service, key).and_then(|e| e.get_password()) {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set(service: &str, key: &str, value: &str) -> Result<(), String> {
        ready()?;
        Entry::new(service, key)
            .and_then(|e| e.set_password(value))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod store {
    use std::collections::HashMap;
    use std::sync::Mutex;

    static VALUES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    pub fn get(service: &str, key: &str) -> Result<Option<String>, String> {
        let values = VALUES.lock().unwrap();
        Ok(values
            .as_ref()
            .and_then(|v| v.get(&format!("{service}/{key}")).cloned()))
    }

    pub fn set(service: &str, key: &str, value: &str) -> Result<(), String> {
        VALUES
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(format!("{service}/{key}"), value.into());
        Ok(())
    }
}
