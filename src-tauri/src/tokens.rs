//! Ablage des Erneuerungs-Tokens der Anmeldung (nie das Passwort).
//!
//! Zuerst die Schlüsselverwaltung des Systems (Windows, macOS). Ist sie nicht verfügbar (Linux, gesperrt), liegt das Token in
//! einer Datei im Datenordner der App, die nur der Nutzer lesen kann. Die Oberfläche zeigt an, wo es liegt.

use crate::cloud::{Saved, TokenStore};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(any(windows, target_os = "macos"))]
const SERVICE: &str = "com.armin.wissenszentrum";
#[cfg(any(windows, target_os = "macos"))]
const ACCOUNT: &str = "supabase-session";

#[cfg(any(windows, target_os = "macos"))]
mod native {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(super::SERVICE, super::ACCOUNT).map_err(|e| e.to_string())
    }
    pub fn get() -> Result<Option<String>, String> {
        match entry()?.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn set(value: &str) -> Result<(), String> {
        entry()?.set_password(value).map_err(|e| e.to_string())
    }
    pub fn delete() {
        if let Ok(e) = entry() {
            let _ = e.delete_credential();
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    pub fn get() -> Result<Option<String>, String> {
        Err("keine Schlüsselverwaltung".into())
    }
    pub fn set(_: &str) -> Result<(), String> {
        Err("keine Schlüsselverwaltung".into())
    }
    pub fn delete() {}
}

pub struct Store {
    file: PathBuf,
    /// "keychain" oder "file": wo das Token zuletzt abgelegt wurde
    place: Mutex<&'static str>,
}

fn encode(s: &Saved) -> String {
    json!({ "email": s.email, "userId": s.user_id, "refreshToken": s.refresh_token }).to_string()
}

fn decode(text: &str) -> Option<Saved> {
    let v: Value = serde_json::from_str(text).ok()?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string());
    Some(Saved { email: get("email")?, user_id: get("userId")?, refresh_token: get("refreshToken")? })
}

impl Store {
    pub fn new(file: PathBuf) -> Store {
        Store { file, place: Mutex::new("keychain") }
    }

    /// Wo das Token liegt: „keychain“ (Schlüsselverwaltung des Systems) oder „file“
    pub fn place(&self) -> &'static str {
        if native::get().ok().flatten().is_some() {
            "keychain"
        } else if self.file.is_file() {
            "file"
        } else {
            *self.place.lock().map(|p| p).unwrap_or_else(|e| e.into_inner())
        }
    }

    fn write_file(&self, text: &str) -> Result<(), String> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&self.file, text).map_err(|e| format!("Die Anmeldung konnte nicht gespeichert werden: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.file, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

impl TokenStore for Store {
    fn load(&self) -> Option<Saved> {
        if let Ok(Some(text)) = native::get() {
            if let Some(s) = decode(&text) {
                return Some(s);
            }
        }
        std::fs::read_to_string(&self.file).ok().and_then(|t| decode(&t))
    }

    fn save(&self, saved: &Saved) -> Result<(), String> {
        let text = encode(saved);
        match native::set(&text) {
            Ok(()) => {
                let _ = std::fs::remove_file(&self.file);
                if let Ok(mut p) = self.place.lock() {
                    *p = "keychain";
                }
                Ok(())
            }
            Err(_) => {
                self.write_file(&text)?;
                if let Ok(mut p) = self.place.lock() {
                    *p = "file";
                }
                Ok(())
            }
        }
    }

    fn clear(&self) {
        native::delete();
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> Saved {
        Saved { email: "a@b.c".into(), user_id: "u-1".into(), refresh_token: "geheim".into() }
    }

    #[test]
    fn encoding_roundtrips_and_garbage_is_ignored() {
        assert_eq!(decode(&encode(&saved())), Some(saved()));
        assert_eq!(decode("kein json"), None);
        assert_eq!(decode("{\"email\":\"x\"}"), None);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn without_a_system_keychain_the_token_lives_in_a_private_file() {
        let dir = std::env::temp_dir().join(format!("wz-tokens-{}", std::process::id()));
        let store = Store::new(dir.join("sub").join("session.json"));
        assert!(store.load().is_none());
        store.save(&saved()).unwrap();
        assert_eq!(store.load(), Some(saved()));
        assert_eq!(store.place(), "file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("sub").join("session.json")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        store.clear();
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
