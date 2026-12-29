// Die Werkzeugliste des Assistenten ist ein großes json!-Makro und braucht mehr Rekursionstiefe als üblich
#![recursion_limit = "512"]

mod assistant;
mod chatfiles;
mod chats;
mod claude_code;
mod backup;
mod cloud;
mod cloudcmd;
mod db;
mod docbuild;
mod dochtml;
mod docs;
mod events;
mod files;
mod heic;
mod localonly;
mod mcp;
mod notes;
mod office;
mod profile;
mod plans;
mod projects;
mod diagrams;
mod tasks;
mod track;
mod syncer;
mod tokens;
mod wire;

use db::Db;
use events::{Event, EventInput};
use docs::{DocInput, DocPage};
use notes::{Note, NoteInput};
use profile::{LocationInfo, Profile};
use diagrams::{Diagram, Doc as DiagramDoc};
use rusqlite::Connection;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tasks::{Bucket, BucketInput, Task, TaskInput};
use tauri::{AppHandle, Emitter, Manager, State};

fn lock<'a>(db: &'a State<Db>) -> Result<MutexGuard<'a, Connection>, String> {
    db.0.lock().map_err(|_| "Datenbank ist gesperrt.".to_string())
}

// --- Erster Start -------------------------------------------------------------

/// Pfade und Zustand des Starts: wo die Konfiguration liegt und welche Datenbank gerade offen ist.
struct AppInfo {
    config_file: PathBuf,
    default_dir: PathBuf,
    /// Datei der geöffneten Datenbank, solange das Onboarding noch aussteht: None
    db_file: Mutex<Option<PathBuf>>,
    /// Hinweis, falls die zuletzt verwendete Datenbank nicht geöffnet werden konnte
    problem: Mutex<Option<String>>,
    /// Sicherungen vor dem Überschreiben durch den Abgleich
    backup_dir: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppState {
    onboarded: bool,
    profile: Option<Profile>,
    /// Vollständiger Pfad der Datenbankdatei
    db_path: Option<String>,
    /// Vorschlag für den Speicherort im Onboarding
    default_dir: String,
    problem: Option<String>,
}

fn app_state_of(db: &State<Db>, info: &State<AppInfo>) -> Result<AppState, String> {
    let file = info.db_file.lock().map_err(|_| "Zustand ist gesperrt.".to_string())?.clone();
    let problem = info.problem.lock().map_err(|_| "Zustand ist gesperrt.".to_string())?.clone();
    let profile = match &file {
        Some(_) => {
            let conn = lock(db)?;
            profile::read_profile(&conn)?
        }
        None => None,
    };
    Ok(AppState {
        onboarded: file.is_some() && profile.is_some(),
        db_path: file.map(|f| f.to_string_lossy().into_owned()),
        profile,
        default_dir: info.default_dir.to_string_lossy().into_owned(),
        problem,
    })
}

#[tauri::command]
fn app_state(db: State<Db>, info: State<AppInfo>) -> Result<AppState, String> {
    app_state_of(&db, &info)
}

#[tauri::command]
fn inspect_location(dir: String) -> LocationInfo {
    profile::inspect_location(&dir)
}

#[tauri::command]
fn inspect_database_file(path: String) -> LocationInfo {
    profile::inspect_file(&path)
}

/// Öffnet eine vorhandene Datenbankdatei und merkt sich ihren Ort.
#[tauri::command]
fn open_existing_database(db: State<Db>, info: State<AppInfo>, path: String, first_name: String, last_name: String) -> Result<AppState, String> {
    let (conn, file, _) = profile::open_existing(&info.config_file, &path, &first_name, &last_name)?;
    {
        let mut guard = lock(&db)?;
        *guard = conn;
    }
    *info.db_file.lock().map_err(|_| "Zustand ist gesperrt.".to_string())? = Some(file);
    *info.problem.lock().map_err(|_| "Zustand ist gesperrt.".to_string())? = None;
    app_state_of(&db, &info)
}

/// Ändert Vor- und Nachname.
#[tauri::command]
fn update_profile(db: State<Db>, first_name: String, last_name: String) -> Result<profile::Profile, String> {
    let conn = lock(&db)?;
    profile::update_profile(&conn, &first_name, &last_name)
}

#[tauri::command]
fn complete_onboarding(db: State<Db>, info: State<AppInfo>, first_name: String, last_name: String, dir: String) -> Result<AppState, String> {
    let (conn, file, _) = profile::onboard(&info.config_file, &dir, &first_name, &last_name)?;
    {
        let mut guard = lock(&db)?;
        *guard = conn;
    }
    *info.db_file.lock().map_err(|_| "Zustand ist gesperrt.".to_string())? = Some(file);
    *info.problem.lock().map_err(|_| "Zustand ist gesperrt.".to_string())? = None;
    app_state_of(&db, &info)
}

// --- Protokoll ----------------------------------------------------------------

/// Öffnet eine Datei, einen Ordner oder eine Adresse mit dem Standardprogramm des Systems.
fn open_with_system(target: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut cmd = std::process::Command::new("xdg-open");
        // Aus einem AppImage heraus würden die mitgelieferten Bibliotheken auch das fremde Programm erreichen und es stören
        if std::env::var_os("APPIMAGE").is_some() {
            cmd.env_remove("LD_LIBRARY_PATH").env_remove("LD_PRELOAD");
        }
        cmd
    };
    cmd.arg(target).spawn().map(|_| ())
}

/// Öffnet den Ordner mit den Protokolldateien im Dateimanager.
#[tauri::command]
fn open_log_folder(app: AppHandle) -> Result<(), String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Der Protokollordner konnte nicht angelegt werden: {e}"))?;
    open_with_system(&dir).map_err(|e| format!("Der Ordner konnte nicht geöffnet werden: {e}"))
}

/// Seite mit den Installern, für Rechner ohne automatische Updates. Fest eingebaut, damit der Aufruf nichts anderes öffnen kann.
const DOWNLOAD_PAGE: &str = "https://github.com/dreipac/Wissenszentrum/releases/latest";

/// Öffnet die Download-Seite im Standardbrowser. Die App selbst baut dabei keine Verbindung auf.
#[tauri::command]
fn open_download_page() -> Result<(), String> {
    open_with_system(DOWNLOAD_PAGE).map_err(|e| format!("Der Browser konnte nicht geöffnet werden: {e}"))
}

/// Öffnet eine Adresse aus einem Verweis im Standardprogramm (Browser oder Mail). Nur Web- und E-Mail-Adressen: alles
/// andere lehnt die Prüfung ab, damit ein Verweis nie eine Datei oder ein Programm starten kann.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    let url = diagrams::check_url(&url)?;
    open_with_system(&url).map_err(|e| format!("Der Link konnte nicht geöffnet werden: {e}"))
}

/// Schreibt einen unerwarteten Fehler samt Ort ins Protokoll, bevor das Programm endet (im Release bricht ein Panic ab).
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("Unerwarteter Fehler: {info}\n{}", std::backtrace::Backtrace::force_capture());
        log::logger().flush();
        previous(info);
    }));
}

// --- Sicherung ----------------------------------------------------------------

/// Weder Export noch Wiederherstellung dürfen die geöffnete Datenbankdatei selbst anfassen.
fn check_not_live(info: &State<AppInfo>, path: &Path) -> Result<(), String> {
    let live = info.db_file.lock().map_err(|_| "Zustand ist gesperrt.".to_string())?.clone();
    let Some(live) = live else { return Err("Es ist noch keine Datenbank geöffnet.".into()) };
    let same = match (path.canonicalize(), live.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return Err("Das ist die Datenbank, mit der die App gerade arbeitet. Bitte wähle eine andere Datei.".into());
    }
    Ok(())
}

/// Schreibt eine Sicherungskopie der Datenbank an den gewählten Ort (ohne den API-Key dieses Rechners).
#[tauri::command]
fn export_backup(db: State<Db>, info: State<AppInfo>, path: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("Es wurde kein Ziel gewählt.".into());
    }
    let target = PathBuf::from(path.trim());
    check_not_live(&info, &target)?;
    let conn = lock(&db)?;
    backup::export_snapshot(&conn, &target)
}

/// Ersetzt die Daten durch eine Sicherungsdatei. Der bisherige Stand wird vorher im Datenordner der App gesichert.
#[tauri::command]
fn restore_backup(db: State<Db>, info: State<AppInfo>, path: String) -> Result<(), String> {
    let source = PathBuf::from(path.trim());
    if path.trim().is_empty() || !source.is_file() {
        return Err("Die Datei wurde nicht gefunden.".into());
    }
    check_not_live(&info, &source)?;
    std::fs::create_dir_all(&info.backup_dir).map_err(|e| format!("Der Sicherungsordner konnte nicht angelegt werden: {e}"))?;
    // Mit einer Kopie arbeiten, damit neben der gewählten Datei nichts entsteht
    let tmp = info.backup_dir.join("wiederherstellen.tmp.db");
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(&source, &tmp).map_err(|e| format!("Die Datei konnte nicht gelesen werden: {e}"))?;
    let result = {
        let mut guard = lock(&db)?;
        backup::restore_file(&mut guard, &info.backup_dir, &tmp, "Die Datei", "sicherung-vor-wiederherstellen-")
    };
    let _ = std::fs::remove_file(&tmp);
    result
}

// --- Kalender ---------------------------------------------------------------

#[tauri::command]
fn list_events(db: State<Db>, from: String, to: String) -> Result<Vec<Event>, String> {
    let conn = lock(&db)?;
    events::list_events(&conn, &from, &to)
}

#[tauri::command]
fn create_event(db: State<Db>, input: EventInput) -> Result<Event, String> {
    let conn = lock(&db)?;
    events::create_event(&conn, &input)
}

#[tauri::command]
fn update_event(db: State<Db>, id: i64, input: EventInput) -> Result<Event, String> {
    let conn = lock(&db)?;
    events::update_event(&conn, id, &input)
}

#[tauri::command]
fn delete_event(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    events::delete_event(&conn, id)
}

// --- Aufgaben ---------------------------------------------------------------

#[tauri::command]
fn list_buckets(db: State<Db>) -> Result<Vec<Bucket>, String> {
    let conn = lock(&db)?;
    tasks::list_buckets(&conn)
}

#[tauri::command]
fn create_bucket(db: State<Db>, input: BucketInput) -> Result<Bucket, String> {
    let conn = lock(&db)?;
    tasks::create_bucket(&conn, &input)
}

#[tauri::command]
fn update_bucket(db: State<Db>, id: i64, input: BucketInput) -> Result<Bucket, String> {
    let conn = lock(&db)?;
    tasks::update_bucket(&conn, id, &input)
}

#[tauri::command]
fn reorder_buckets(db: State<Db>, ids: Vec<i64>) -> Result<(), String> {
    let conn = lock(&db)?;
    tasks::reorder_buckets(&conn, &ids)
}

#[tauri::command]
fn delete_bucket(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    tasks::delete_bucket(&conn, id)
}

#[tauri::command]
fn list_tasks(db: State<Db>) -> Result<Vec<Task>, String> {
    let conn = lock(&db)?;
    tasks::list_tasks(&conn)
}

#[tauri::command]
fn create_task(db: State<Db>, input: TaskInput) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::create_task(&conn, &input)
}

#[tauri::command]
fn update_task(db: State<Db>, id: i64, input: TaskInput) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::update_task(&conn, id, &input)
}

#[tauri::command]
fn delete_task(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    tasks::delete_task(&conn, id)
}

#[tauri::command]
fn move_task(db: State<Db>, id: i64, bucket_id: Option<i64>, before_task_id: Option<i64>) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::move_task(&conn, id, bucket_id, before_task_id)
}

#[tauri::command]
fn set_task_dates(db: State<Db>, id: i64, start_date: Option<String>, due_date: Option<String>) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::set_task_dates(&conn, id, start_date.as_deref(), due_date.as_deref())
}

#[tauri::command]
fn set_subtask_done(db: State<Db>, id: i64, done: bool) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::set_subtask_done(&conn, id, done)
}

#[tauri::command]
fn set_task_done(db: State<Db>, id: i64, done: bool) -> Result<Task, String> {
    let conn = lock(&db)?;
    tasks::set_task_done(&conn, id, done)
}

// --- Notizen ----------------------------------------------------------------

#[tauri::command]
fn list_notes(db: State<Db>) -> Result<Vec<Note>, String> {
    let conn = lock(&db)?;
    notes::list_notes(&conn)
}

#[tauri::command]
fn create_note(db: State<Db>, input: NoteInput) -> Result<Note, String> {
    let conn = lock(&db)?;
    notes::create_note(&conn, &input)
}

#[tauri::command]
fn update_note(db: State<Db>, id: i64, input: NoteInput) -> Result<Note, String> {
    let conn = lock(&db)?;
    notes::update_note(&conn, id, &input)
}

#[tauri::command]
fn set_note_pinned(db: State<Db>, id: i64, pinned: bool) -> Result<Note, String> {
    let conn = lock(&db)?;
    notes::set_note_pinned(&conn, id, pinned)
}

#[tauri::command]
fn delete_note(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    notes::delete_note(&conn, id)
}

#[tauri::command]
fn purge_empty_notes(db: State<Db>, except_id: Option<i64>) -> Result<usize, String> {
    let conn = lock(&db)?;
    notes::purge_empty_notes(&conn, except_id)
}

// --- Dokumentation ---------------------------------------------------------

#[tauri::command]
fn list_doc_pages(db: State<Db>) -> Result<Vec<DocPage>, String> {
    let conn = lock(&db)?;
    docs::list_pages(&conn)
}

/// Nimmt die Bytes eines Bildes als rohen Anfragekörper entgegen (kein JSON, damit große Bilder schnell sind); den Typ nennt der Header `x-mime`.
#[tauri::command]
fn add_doc_image(db: State<Db>, request: tauri::ipc::Request<'_>) -> Result<i64, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Das Bild kam nicht an.".into());
    };
    let mime = request.headers().get("x-mime").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let conn = lock(&db)?;
    docs::add_image(&conn, &mime, bytes)
}

#[tauri::command]
fn get_doc_image(db: State<Db>, id: i64) -> Result<tauri::ipc::Response, String> {
    let conn = lock(&db)?;
    let (_, data) = docs::get_image(&conn, id)?;
    Ok(tauri::ipc::Response::new(data))
}

/// Speichert einen Dateianhang. Rohe Bytes als Körper, Dateiname (prozentkodiert) und Typ stehen in den Kopfzeilen `x-name` und `x-mime`.
#[tauri::command]
fn add_attachment(db: State<Db>, request: tauri::ipc::Request<'_>) -> Result<files::FileInfo, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Die Datei kam nicht an.".into());
    };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let name = files::percent_decode(&header("x-name"));
    let conn = lock(&db)?;
    files::add(&conn, &name, &header("x-mime"), bytes)
}

/// Schreibt einen Export (Word-Datei) an den im Dialog gewählten Ort. Rohe Bytes als Körper, der Pfad steht prozentkodiert
/// in der Kopfzeile `x-path`.
#[tauri::command]
fn write_export_file(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Die Datei kam nicht an.".into());
    };
    let path = request.headers().get("x-path").and_then(|v| v.to_str().ok()).map(files::percent_decode).unwrap_or_default();
    files::write_export(&path, bytes)
}

/// Schreibt einen Anhang an einen vom Nutzer gewählten Ort („Speichern unter“).
#[tauri::command]
fn save_attachment(db: State<Db>, id: i64, path: String) -> Result<(), String> {
    let (_, data) = {
        let conn = lock(&db)?;
        files::get(&conn, id)?
    };
    std::fs::write(&path, data).map_err(|e| format!("Die Datei konnte nicht gespeichert werden: {e}"))
}

/// Öffnet einen Anhang mit dem Standardprogramm: wird dafür in einen temporären Ordner geschrieben. Programme und Skripte
/// werden nie direkt geöffnet. Die Datei wird beobachtet: speichert man sie im Programm (z. B. in Word), wandert der neue
/// Stand zurück in den Anhang (`flush_attachments`).
#[tauri::command]
fn open_attachment(db: State<Db>, watches: State<files::Watches>, id: i64) -> Result<(), String> {
    let (name, data) = {
        let conn = lock(&db)?;
        files::get(&conn, id)?
    };
    if !files::can_open(&name) {
        return Err("Dieser Dateityp wird aus Sicherheitsgründen nicht direkt geöffnet. Nutze „Speichern unter“.".into());
    }
    // Ist die Datei schon offen, wird dieselbe wieder gezeigt: sie ist gesperrt und könnte ungespeicherte Änderungen tragen
    let path = match watches.open_path(id) {
        Some(path) => path,
        None => {
            let dir = std::env::temp_dir().join("wissenszentrum-dateien");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!("{id}-{name}"));
            std::fs::write(&path, data).map_err(|e| format!("Die Datei konnte nicht vorbereitet werden: {e}"))?;
            watches.watch(id, path.clone());
            path
        }
    };
    open_with_system(&path).map_err(|e| format!("Die Datei konnte nicht geöffnet werden: {e}"))
}

/// Übernimmt Änderungen an geöffneten Anhängen in die Datenbank und meldet sie der Oberfläche
/// (Ereignis `attachment-changed`, damit z. B. die Größe auf der Karte stimmt).
fn flush_attachments(app: &AppHandle, settle: bool) {
    let (Some(db), Some(watches)) = (app.try_state::<Db>(), app.try_state::<files::Watches>()) else { return };
    if watches.is_empty() {
        return;
    }
    let updated = match db.0.lock() {
        Ok(conn) => files::sync_changes(&conn, &watches, settle),
        Err(_) => return,
    };
    for info in updated {
        let _ = app.emit("attachment-changed", info);
    }
}

#[tauri::command]
fn create_doc_page(db: State<Db>, parent_id: Option<i64>, title: String, kind: String, local_only: Option<bool>) -> Result<DocPage, String> {
    let conn = lock(&db)?;
    docs::create_page_with(&conn, parent_id, &title, &kind, local_only.unwrap_or(false))
}

/// Stellt ein, ob eine Seite oder ein Ordner (samt Inhalt) auf diesem Rechner bleibt und nicht synchronisiert wird.
/// Liefert die Zahl der Einträge, bei denen sich das Merkmal geändert hat.
#[tauri::command]
fn set_doc_local_only(db: State<Db>, id: i64, local_only: bool, with_children: bool) -> Result<usize, String> {
    let conn = lock(&db)?;
    docs::set_local_only(&conn, id, local_only, with_children)
}

/// Legt Ordner und Seiten samt Inhalt in einem Zug an (ganz oder gar nicht). Kommt aus bestätigten Vorschlägen des Assistenten.
#[tauri::command]
fn create_doc_tree(db: State<Db>, parent_id: Option<i64>, nodes: Vec<docbuild::DocNodeSpec>) -> Result<Vec<i64>, String> {
    let conn = lock(&db)?;
    docbuild::create_tree(&conn, parent_id, &nodes)
}

/// Setzt eine vom Assistenten vorgeschlagene und bestätigte Änderung an einer Seite um. Die Seite darf sich seit dem
/// Vorschlag nicht geändert haben.
#[tauri::command]
fn apply_doc_edit(db: State<Db>, id: i64, base_updated_at: String, new_title: Option<String>, ops: Vec<dochtml::EditOp>) -> Result<DocPage, String> {
    let conn = lock(&db)?;
    dochtml::apply_to_page(&conn, id, &base_updated_at, new_title.as_deref(), &ops)
}

#[tauri::command]
fn add_project_file(db: State<Db>, project_id: i64, file_id: i64) -> Result<projects::Project, String> {
    let conn = lock(&db)?;
    projects::add_file(&conn, project_id, file_id)
}

#[tauri::command]
fn remove_project_file(db: State<Db>, project_id: i64, file_id: i64) -> Result<projects::Project, String> {
    let conn = lock(&db)?;
    projects::remove_file(&conn, project_id, file_id)
}

#[tauri::command]
fn list_assistant_projects(db: State<Db>) -> Result<Vec<projects::Project>, String> {
    let conn = lock(&db)?;
    projects::list(&conn)
}

#[tauri::command]
fn create_assistant_project(db: State<Db>, input: projects::ProjectInput) -> Result<projects::Project, String> {
    let conn = lock(&db)?;
    projects::create(&conn, &input)
}

#[tauri::command]
fn update_assistant_project(db: State<Db>, id: i64, input: projects::ProjectInput) -> Result<projects::Project, String> {
    let conn = lock(&db)?;
    projects::update(&conn, id, &input)
}

#[tauri::command]
fn delete_assistant_project(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    projects::delete(&conn, id)
}

// --- Pläne ----------------------------------------------------------------------------------------

#[tauri::command]
fn list_plans(db: State<Db>, project_id: i64) -> Result<Vec<plans::Plan>, String> {
    let conn = lock(&db)?;
    plans::list(&conn, project_id)
}

#[tauri::command]
fn update_plan(db: State<Db>, id: i64, title: String, goal: String) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::update(&conn, id, &title, &goal)
}

#[tauri::command]
fn start_plan(db: State<Db>, id: i64) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::start(&conn, id)
}

#[tauri::command]
fn delete_plan(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    plans::delete(&conn, id)
}

#[tauri::command]
fn add_plan_step(db: State<Db>, plan_id: i64, after: Option<i64>, input: plans::StepInput) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::add_step(&conn, plan_id, after, &input)
}

#[tauri::command]
fn update_plan_step(db: State<Db>, id: i64, input: plans::StepInput) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::update_step(&conn, id, &input)
}

#[tauri::command]
fn delete_plan_step(db: State<Db>, id: i64) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::delete_step(&conn, id)
}

#[tauri::command]
fn move_plan_step(db: State<Db>, id: i64, delta: i64) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::move_step(&conn, id, delta)
}

#[tauri::command]
fn set_plan_step_status(db: State<Db>, id: i64, status: String, result: String) -> Result<plans::Plan, String> {
    let conn = lock(&db)?;
    plans::set_step_status(&conn, id, &status, &result)
}

#[tauri::command]
fn update_doc_page(db: State<Db>, id: i64, input: DocInput) -> Result<DocPage, String> {
    let conn = lock(&db)?;
    docs::update_page(&conn, id, &input)
}

#[tauri::command]
fn set_doc_favorite(db: State<Db>, id: i64, favorite: bool) -> Result<(), String> {
    let conn = lock(&db)?;
    docs::set_favorite(&conn, id, favorite)
}

#[tauri::command]
fn set_doc_layout(db: State<Db>, id: i64, layout: String) -> Result<(), String> {
    let conn = lock(&db)?;
    docs::set_layout(&conn, id, &layout)
}

#[tauri::command]
fn move_doc_page(db: State<Db>, id: i64, parent_id: Option<i64>) -> Result<(), String> {
    let conn = lock(&db)?;
    docs::move_page(&conn, id, parent_id)
}

/// Setzt eine Seite unter einen Elternteil an eine bestimmte Stelle (Ziehen im Baum).
#[tauri::command]
fn place_doc_page(db: State<Db>, id: i64, parent_id: Option<i64>, index: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    docs::place_page(&conn, id, parent_id, index.max(0) as usize)
}

#[tauri::command]
fn shift_doc_page(db: State<Db>, id: i64, delta: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    docs::shift_page(&conn, id, delta)
}

#[tauri::command]
fn delete_doc_page(db: State<Db>, id: i64) -> Result<usize, String> {
    let conn = lock(&db)?;
    docs::delete_page(&conn, id)
}

// --- Diagramme --------------------------------------------------------------

#[tauri::command]
fn list_diagrams(db: State<Db>) -> Result<Vec<Diagram>, String> {
    let conn = lock(&db)?;
    diagrams::list_diagrams(&conn)
}

#[tauri::command]
fn create_diagram(db: State<Db>, title: String, local_only: Option<bool>) -> Result<i64, String> {
    let conn = lock(&db)?;
    diagrams::create_diagram_with(&conn, &title, local_only.unwrap_or(false))
}

#[tauri::command]
fn set_diagram_local_only(db: State<Db>, id: i64, local_only: bool) -> Result<(), String> {
    let conn = lock(&db)?;
    diagrams::set_local_only(&conn, id, local_only)
}

#[tauri::command]
fn rename_diagram(db: State<Db>, id: i64, title: String) -> Result<(), String> {
    let conn = lock(&db)?;
    diagrams::rename_diagram(&conn, id, &title)
}

#[tauri::command]
fn delete_diagram(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = lock(&db)?;
    diagrams::delete_diagram(&conn, id)
}

#[tauri::command]
fn duplicate_diagram(db: State<Db>, id: i64) -> Result<i64, String> {
    let conn = lock(&db)?;
    diagrams::duplicate_diagram(&conn, id)
}

/// Speichert den ganzen Inhalt eines Diagramms in einem Zug; liefert den neuen Änderungszeitpunkt.
#[tauri::command]
fn save_diagram(db: State<Db>, id: i64, doc: DiagramDoc) -> Result<String, String> {
    let conn = lock(&db)?;
    diagrams::save_diagram(&conn, id, doc)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: Some("wissenszentrum".into()) }),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                ])
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(3))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .on_window_event(|window, event| {
            // Mit Abgleich über den Server erst die letzten Änderungen senden (kurz), dann schließen
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                // Was in Word gerade gespeichert wurde, soll nicht verloren gehen
                flush_attachments(&app, false);
                let cloud_work = cloudcmd::has_work_on_exit(&app);
                if !cloud_work {
                    return;
                }
                api.prevent_close();
                let window = window.clone();
                std::thread::spawn(move || {
                    cloudcmd::sync_on_exit(&app);
                    let _ = window.destroy();
                });
            }
        })
        .setup(|app| {
            // Windows: %APPDATA%\com.armin.wissenszentrum\config.json merkt sich den Speicherort der Datenbank
            log::info!("Wissenszentrum {} startet", app.package_info().version);
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let config_file = data_dir.join("config.json");
            let configured = profile::read_config(&config_file);
            let default_dir = configured
                .as_ref()
                .and_then(|file| file.parent().map(PathBuf::from))
                .or_else(|| app.path().document_dir().ok().map(|d| d.join("Wissenszentrum")))
                .unwrap_or_else(|| data_dir.clone());

            // Nur mit Konfiguration und gespeichertem Profil gilt das Onboarding als abgeschlossen
            let mut opened: Option<(Connection, PathBuf)> = None;
            let mut problem = None;
            if let Some(file) = configured {
                if !file.is_file() {
                    // Nicht neu anlegen: Laufwerk oder Ordner fehlt vielleicht nur vorübergehend
                    problem = Some(format!("Die Datenbank unter „{}“ wurde nicht gefunden.", file.display()));
                } else {
                    match profile::open_file(&file) {
                        Ok(conn) if matches!(profile::read_profile(&conn), Ok(Some(_))) => opened = Some((conn, file)),
                        Ok(_) => {}
                        Err(e) => problem = Some(format!("Die Datenbank unter „{}“ konnte nicht geöffnet werden. {e}", file.display())),
                    }
                }
            }
            if let Some(message) = &problem {
                log::error!("Start ohne Datenbank: {message}");
            }
            let backup_dir = data_dir.join("sicherungen");
            let (conn, db_file) = match opened {
                Some((conn, file)) => (conn, Some(file)),
                None => {
                    // Platzhalter bis zum Onboarding, damit alle Befehle eine Verbindung vorfinden
                    let conn = Connection::open_in_memory()?;
                    db::init(&conn)?;
                    (conn, None)
                }
            };
            app.manage(Db(Mutex::new(conn)));
            // Die Chats des Assistenten bleiben auf diesem Rechner: eigene Datei im lokalen Datenordner, nie im Abgleich
            let chat_conn = Connection::open(data_dir.join(chats::FILE_NAME)).and_then(|c| chats::init(&c).map(|_| c)).unwrap_or_else(|e| {
                log::error!("Die Chat-Datenbank konnte nicht geöffnet werden, die Chats gelten nur für diese Sitzung: {e}");
                let c = Connection::open_in_memory().expect("Speicher-Datenbank");
                let _ = chats::init(&c);
                c
            });
            app.manage(chats::ChatDb(Mutex::new(chat_conn)));
            app.manage(files::Watches::default());
            app.manage(cloudcmd::CloudState::new(data_dir.join("cloud-session.json")));
            // Speichert man einen geöffneten Anhang im Programm, landet der neue Stand nach kurzer Zeit im Anhang
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                flush_attachments(&handle, true);
            });
            app.manage(AppInfo {
                config_file,
                default_dir,
                db_file: Mutex::new(db_file),
                problem: Mutex::new(problem),
                backup_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cloudcmd::cloud_status,
            cloudcmd::cloud_login,
            cloudcmd::cloud_logout,
            cloudcmd::cloud_inspect,
            cloudcmd::cloud_connect,
            cloudcmd::cloud_sync,
            app_state,
            export_backup,
            restore_backup,
            open_log_folder,
            open_download_page,
            open_link,
            inspect_location,
            inspect_database_file,
            open_existing_database,
            complete_onboarding,
            update_profile,
            list_events,
            create_event,
            update_event,
            delete_event,
            list_buckets,
            create_bucket,
            update_bucket,
            reorder_buckets,
            delete_bucket,
            list_tasks,
            create_task,
            update_task,
            delete_task,
            move_task,
            set_subtask_done,
            set_task_dates,
            set_task_done,
            list_notes,
            create_note,
            update_note,
            set_note_pinned,
            delete_note,
            purge_empty_notes,
            list_doc_pages,
            add_doc_image,
            get_doc_image,
            add_attachment,
            save_attachment,
            write_export_file,
            open_attachment,
            create_doc_page,
            create_doc_tree,
            list_assistant_projects,
            list_plans,
            update_plan,
            start_plan,
            delete_plan,
            add_plan_step,
            update_plan_step,
            delete_plan_step,
            move_plan_step,
            set_plan_step_status,
            add_project_file,
            remove_project_file,
            create_assistant_project,
            update_assistant_project,
            delete_assistant_project,
            apply_doc_edit,
            update_doc_page,
            set_doc_favorite,
            set_doc_local_only,
            set_doc_layout,
            move_doc_page,
            shift_doc_page,
            place_doc_page,
            delete_doc_page,
            list_diagrams,
            create_diagram,
            rename_diagram,
            set_diagram_local_only,
            delete_diagram,
            duplicate_diagram,
            save_diagram,
            assistant::assistant_status,
            assistant::set_assistant_model,
            assistant::set_assistant_cli_path,
            assistant::assistant_check,
            assistant::assistant_cancel,
            assistant::assistant_ask,
            chats::list_chats,
            chats::create_chat,
            chats::rename_chat,
            chats::pin_chat,
            chats::move_chat,
            chats::delete_chat,
            chats::load_chat,
            chats::save_chat_message,
            chats::delete_chat_messages_from,
            chats::search_chats
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten von Wissenszentrum");
}
