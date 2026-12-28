//! Befehle der Oberfläche für den Abgleich mit Supabase: Anmelden, Status, Abgleichen.
//!
//! Der Abgleich selbst steht in `syncer.rs`, die Verbindung in `cloud.rs`. Hier nur der Zustand der laufenden App (Anmeldung,
//! „läuft gerade“, letztes Ergebnis) und die Tauri-Befehle. Die Anfragen blockieren und laufen darum in `spawn_blocking`.

use crate::cloud::{self, Http, Saved, TokenStore};
use crate::db::Db;
use crate::syncer::{self, Report};
use crate::tokens::Store;
use crate::AppInfo;
use rusqlite::Connection;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

#[derive(Default)]
struct Last {
    error: Option<String>,
    report: Option<Report>,
}

pub struct CloudState {
    /// `None`, wenn die App ohne Zugangsdaten gebaut wurde
    http: Option<Arc<Http>>,
    store: Arc<Store>,
    running: AtomicBool,
    last: Mutex<Last>,
}

/// Reicht den gemeinsam genutzten Speicher an `Http` weiter
struct Shared(Arc<Store>);

impl TokenStore for Shared {
    fn load(&self) -> Option<Saved> {
        self.0.load()
    }
    fn save(&self, saved: &Saved) -> Result<(), String> {
        self.0.save(saved)
    }
    fn clear(&self) {
        self.0.clear()
    }
}

impl CloudState {
    pub fn new(token_file: std::path::PathBuf) -> CloudState {
        let store = Arc::new(Store::new(token_file));
        let http = cloud::config().and_then(|c| Http::new(c, Box::new(Shared(store.clone()))).map_err(|e| log::error!("Abgleich nicht verfügbar: {e}")).ok()).map(Arc::new);
        CloudState { http, store, running: AtomicBool::new(false), last: Mutex::new(Last::default()) }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    /// Diese Version kennt einen Server (Zugangsdaten beim Bauen eingebettet)
    available: bool,
    signed_in: bool,
    email: Option<String>,
    /// Angemeldet, aber diese Datenbank wurde noch nie mit dem Server verbunden: Die Oberfläche fragt, wie
    needs_connect: bool,
    /// Änderungen, die noch auf das Senden warten
    pending: i64,
    syncing: bool,
    /// UTC, `YYYY-MM-DD HH:MM:SS`
    last_synced_at: Option<String>,
    error: Option<String>,
    /// Der Fehler ist nur fehlende Verbindung (kein Grund zur Sorge, die Änderungen warten)
    offline: bool,
    /// Die Anmeldung gilt nicht mehr, ein neues Anmelden ist nötig
    needs_login: bool,
    report: Option<Report>,
    device_name: String,
    /// „keychain“ oder „file“
    token_place: String,
    /// Seiten und Ordner, die nur auf diesem Rechner bleiben
    local_pages: usize,
    /// Diagramme, die nur auf diesem Rechner bleiben
    local_diagrams: usize,
}

fn status(app: &AppHandle) -> Result<CloudStatus, String> {
    let cs = app.state::<CloudState>();
    let db = app.state::<Db>();
    let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
    Ok(status_with(&cs, &conn))
}

fn status_with(cs: &CloudState, conn: &Connection) -> CloudStatus {
    let who = cs.http.as_ref().and_then(|h| h.who());
    let account = syncer::state_get(conn, "account").ok().flatten();
    let last = cs.last.lock().map(|l| (l.error.clone(), l.report.clone())).unwrap_or_default();
    let (mut error, report) = last;
    if let (Some(w), Some(a)) = (&who, &account) {
        if &w.user_id != a {
            error = Some("Diese Datenbank gehört zu einem anderen Konto.".into());
        }
    }
    let needs_login = who.is_none() && account.is_some() && cs.http.is_some() || error.as_deref() == Some(cloud::AUTH_EXPIRED);
    let scope = crate::localonly::scope(conn).unwrap_or_default();
    CloudStatus {
        available: cs.http.is_some(),
        signed_in: who.is_some(),
        needs_connect: who.is_some() && account.is_none(),
        email: who.map(|w| w.email),
        pending: crate::track::pending_count(conn).unwrap_or(0),
        syncing: cs.running.load(Ordering::SeqCst),
        last_synced_at: syncer::state_get(conn, "last_synced_at").ok().flatten(),
        offline: error.as_deref() == Some("Keine Verbindung zum Server"),
        error,
        needs_login,
        report,
        device_name: std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default(),
        token_place: cs.store.place().into(),
        local_pages: scope.pages.len(),
        local_diagrams: scope.diagrams.len(),
    }
}

fn http_of(cs: &CloudState) -> Result<Arc<Http>, String> {
    cs.http.clone().ok_or_else(|| "Der Abgleich ist in dieser Version nicht eingerichtet.".to_string())
}

async fn blocking<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cloud_status(app: AppHandle) -> Result<CloudStatus, String> {
    blocking(app, status).await
}

#[tauri::command]
pub async fn cloud_login(app: AppHandle, email: String, password: String) -> Result<CloudStatus, String> {
    blocking(app, move |app| {
        let cs = app.state::<CloudState>();
        let http = http_of(&cs)?;
        let saved = http.login(&email, &password)?;
        let db = app.state::<Db>();
        let account = {
            let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
            syncer::state_get(&conn, "account")?
        };
        if account.map(|a| a != saved.user_id).unwrap_or(false) {
            http.logout();
            return Err("Diese Datenbank ist schon mit einem anderen Konto verbunden.".into());
        }
        if let Ok(mut l) = cs.last.lock() {
            l.error = None;
        }
        status(app)
    })
    .await
}

#[tauri::command]
pub async fn cloud_logout(app: AppHandle) -> Result<CloudStatus, String> {
    blocking(app, |app| {
        let cs = app.state::<CloudState>();
        if let Some(h) = &cs.http {
            h.logout();
        }
        if let Ok(mut l) = cs.last.lock() {
            *l = Last::default();
        }
        status(app)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspect {
    /// Lebende Einträge auf dem Server (Gelöschtes zählt nicht)
    server_rows: i64,
    /// Einträge auf diesem Rechner, die abgeglichen würden
    local_rows: i64,
}

/// Vor dem ersten Verbinden: Wie viel liegt auf dem Server, wie viel hier?
#[tauri::command]
pub async fn cloud_inspect(app: AppHandle) -> Result<Inspect, String> {
    blocking(app, |app| {
        let cs = app.state::<CloudState>();
        let http = http_of(&cs)?;
        let server_rows = syncer::count_remote(&*http)?;
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
        Ok(Inspect { server_rows, local_rows: syncer::count_local(&conn)? })
    })
    .await
}

/// Verbindet diese Datenbank zum ersten Mal mit dem Server. `replace`: die lokalen Daten werden durch den Stand des Servers
/// ersetzt (vorher gesichert); `merge`: beides bleibt und wird zusammengeführt (gleiche Einträge können doppelt erscheinen).
#[tauri::command]
pub async fn cloud_connect(app: AppHandle, mode: String) -> Result<CloudStatus, String> {
    if mode != "merge" && mode != "replace" {
        return Err("Unbekannte Auswahl.".into());
    }
    blocking(app, move |app| {
        let cs = app.state::<CloudState>();
        let http = http_of(&cs)?;
        let who = http.who().ok_or("Bitte zuerst anmelden.")?;
        {
            let db = app.state::<Db>();
            let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
            if syncer::state_get(&conn, "account")?.is_some() {
                return Err("Diese Datenbank ist schon verbunden.".into());
            }
            if mode == "replace" {
                let info = app.state::<AppInfo>();
                std::fs::create_dir_all(&info.backup_dir).map_err(|e| format!("Der Sicherungsordner konnte nicht angelegt werden: {e}"))?;
                let file = info.backup_dir.join(format!("sicherung-vor-cloud-{}.db", crate::backup::stamp(&conn)?));
                crate::backup::vacuum_into(&conn, &file)?;
                syncer::reset_to_server(&conn)?;
            }
            syncer::state_set(&conn, "account", &who.user_id)?;
        }
        run_sync(app)
    })
    .await
}

#[tauri::command]
pub async fn cloud_sync(app: AppHandle) -> Result<CloudStatus, String> {
    blocking(app, run_sync).await
}

/// Ein Abgleich. Läuft schon einer, kommt nur der Status zurück.
fn run_sync(app: &AppHandle) -> Result<CloudStatus, String> {
    let cs = app.state::<CloudState>();
    let http = http_of(&cs)?;
    if cs.running.swap(true, Ordering::SeqCst) {
        return status(app);
    }
    let result = (|| {
        let who = http.who().ok_or(cloud::AUTH_EXPIRED.to_string())?;
        let db = app.state::<Db>();
        {
            let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
            match syncer::state_get(&conn, "account")? {
                None => return Err("Diese Datenbank ist noch nicht mit dem Server verbunden.".to_string()),
                Some(a) if a != who.user_id => return Err("Diese Datenbank gehört zu einem anderen Konto.".to_string()),
                _ => {}
            }
        }
        let report = syncer::sync(&db.0, &*http)?;
        let conn = db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())?;
        let now: String = conn.query_row("SELECT datetime('now')", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        syncer::state_set(&conn, "last_synced_at", &now)?;
        Ok(report)
    })();
    cs.running.store(false, Ordering::SeqCst);
    if let Ok(mut last) = cs.last.lock() {
        match result {
            Ok(report) => {
                last.error = None;
                last.report = Some(report);
            }
            Err(e) => last.error = Some(e),
        }
    }
    status(app)
}

/// Beim Schließen: Gibt es noch Ungesendetes, das sich senden lässt?
pub fn has_work_on_exit(app: &AppHandle) -> bool {
    let (Some(cs), Some(db)) = (app.try_state::<CloudState>(), app.try_state::<Db>()) else { return false };
    let Some(http) = cs.http.as_ref() else { return false };
    if http.who().is_none() {
        return false;
    }
    let Ok(conn) = db.0.lock() else { return false };
    syncer::state_get(&conn, "account").ok().flatten().is_some() && crate::track::pending_count(&conn).unwrap_or(0) > 0
}

/// Beim Schließen die letzten Änderungen senden, höchstens ein paar Sekunden lang (ohne Netz geht es sofort weiter)
pub fn sync_on_exit(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    std::thread::spawn(move || {
        let _ = run_sync(&handle);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(8));
}
