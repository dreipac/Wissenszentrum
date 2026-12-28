use std::{env, fs};

/// Zugangsdaten des Abgleichs (Supabase). Sie stehen nicht im Quelltext: Beim Bauen kommen sie aus der Umgebung
/// (in der CI aus den GitHub-Secrets) oder lokal aus `.env.local` im Hauptordner (nicht im Repository).
/// Siehe `supabase/README.md`.
const KEYS: [&str; 2] = ["WZ_SUPABASE_URL", "WZ_SUPABASE_KEY"];

fn main() {
    println!("cargo:rerun-if-changed=../.env.local");
    let local = fs::read_to_string("../.env.local").unwrap_or_default();
    for key in KEYS {
        println!("cargo:rerun-if-env-changed={key}");
        let value = env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).or_else(|| lookup(&local, key));
        if let Some(value) = value {
            println!("cargo:rustc-env={key}={value}");
        }
    }
    tauri_build::build()
}

/// Wert einer Zeile `NAME=Wert` (Anführungszeichen und Leerraum außen werden entfernt, `#` leitet einen Kommentar ein)
fn lookup(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim().trim_matches('"').trim_matches('\'').trim().to_string())
        .find(|value| !value.is_empty())
}
