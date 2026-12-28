//! Zeilenformat des Abgleichs: eine lokale Zeile ⇄ eine Zeile in Supabase.
//!
//! Lokal haben Zeilen fortlaufende Nummern, auf dem Server UUIDs (`sync_map` ordnet sie zu, siehe `track.rs`). Beim Senden
//! werden Nummern in UUIDs übersetzt: in Verweisen (`bucket_id`, …), in Seiten und Notizen (`data-image-id`, `data-file-id`)
//! und in Diagrammen (`nodes[].link.id`). Beim Holen läuft es umgekehrt. Wahrheitswerte sind lokal 0/1, auf dem Server
//! `true`/`false`. Dateien (Bilder, Anhänge) gehen nicht als Zeilenwerte, sondern über den Storage; die Zeile trägt
//! Prüfsumme (`sha256`) und Größe.

#![allow(dead_code)] // wird von der Oberfläche verwendet (Schritt 2d)

use crate::localonly;
use crate::track::{self, KeyKind, Table};
use rusqlite::{params, params_from_iter, types::Value as Sql, Connection, OptionalExtension};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub type Row = Map<String, Value>;

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// Verwaltungsspalten des Servers; sie gehören nicht zum Inhalt einer Zeile
pub const META: [&str; 7] = ["user_id", "id", "sync_rev", "sync_seq", "sync_device", "sync_at", "deleted_at"];

/// Einstellungen, die für alle Rechner gelten. Alles andere (Pfade, Modell) bleibt auf dem Rechner.
pub const SYNCED_SETTINGS: [&str; 2] = ["profile_first_name", "profile_last_name"];

/// Fester Namensraum für Kennungen, die aus Inhalten berechnet werden (UUID v5)
const NAMESPACE: uuid::Uuid = uuid::Uuid::from_bytes(*b"wissenszentrum-1");

pub fn v5(name: &str) -> String {
    uuid::Uuid::new_v5(&NAMESPACE, name.as_bytes()).to_string()
}

/// Verweis auf eine andere Zeile
#[derive(Clone, Copy)]
pub struct Ref {
    pub col: &'static str,
    /// lokale Zieltabelle
    pub to: &'static str,
    /// darf leer sein (sonst bleibt die Zeile lokal, wenn das Ziel nicht abgeglichen wird)
    pub null: bool,
}

const fn r(col: &'static str, to: &'static str, null: bool) -> Ref {
    Ref { col, to, null }
}

pub struct Spec {
    /// lokale Spalten, die nicht an den Server gehen
    pub skip: &'static [&'static str],
    pub refs: &'static [Ref],
    pub bools: &'static [&'static str],
    /// Spalte mit HTML, in dem Bild- und Anhangsnummern stehen
    pub html: Option<&'static str>,
    /// Spalte mit dem Diagramm (JSON)
    pub diagram: Option<&'static str>,
    /// Zeile mit Datei (`data`)
    pub blob: bool,
    /// Bei einem Zusammentreffen mit einer Änderung eines anderen Rechners nur die geänderten Spalten übernehmen (sonst
    /// bleibt die Fassung des Servers, und die eigene wird als Kopie gesichert)
    pub merge: bool,
}

const NONE: Spec = Spec { skip: &[], refs: &[], bools: &[], html: None, diagram: None, blob: false, merge: true };

pub fn spec(local: &str) -> &'static Spec {
    const BUCKETS: Spec = Spec { refs: &[r("on_complete_bucket_id", "buckets", true)], ..NONE };
    const EVENTS: Spec = Spec { bools: &["all_day"], ..NONE };
    const TASKS: Spec = Spec { refs: &[r("bucket_id", "buckets", true), r("event_id", "events", true)], bools: &["done", "show_subtasks", "show_description"], ..NONE };
    const SUBTASKS: Spec = Spec { refs: &[r("task_id", "tasks", false)], bools: &["done"], ..NONE };
    const NOTES: Spec = Spec { bools: &["pinned"], html: Some("content"), merge: false, ..NONE };
    const PAGES: Spec = Spec { skip: &["local_only"], refs: &[r("parent_id", "doc_pages", true)], bools: &["favorite"], html: Some("content"), merge: false, ..NONE };
    const FILES: Spec = Spec { blob: true, ..NONE };
    const DIAGRAMS: Spec = Spec { skip: &["local_only"], diagram: Some("doc"), merge: false, ..NONE };
    const PROJECTS: Spec = Spec { refs: &[r("doc_id", "doc_pages", true)], ..NONE };
    const PROJECT_FILES: Spec = Spec { refs: &[r("project_id", "assistant_projects", false), r("attachment_id", "attachments", false)], ..NONE };
    const PLANS: Spec = Spec { refs: &[r("project_id", "assistant_projects", false)], ..NONE };
    const STEPS: Spec = Spec { refs: &[r("plan_id", "plans", false)], ..NONE };
    match local {
        "buckets" => &BUCKETS,
        "events" => &EVENTS,
        "tasks" => &TASKS,
        "subtasks" => &SUBTASKS,
        "notes" => &NOTES,
        "doc_pages" => &PAGES,
        "doc_images" | "attachments" => &FILES,
        "strategies" => &DIAGRAMS,
        "assistant_projects" => &PROJECTS,
        "assistant_project_files" => &PROJECT_FILES,
        "plans" => &PLANS,
        "plan_steps" => &STEPS,
        _ => &NONE,
    }
}

// --- Was lokal bleibt -------------------------------------------------------------------------------------------------

/// Zeilen, die diesen Rechner nie verlassen: lokale Seiten (samt Vererbung), Diagramme, nur dort benutzte Bilder und
/// Anhänge, Einstellungen außerhalb von `SYNCED_SETTINGS`
pub struct Scope {
    sets: HashMap<&'static str, HashSet<i64>>,
}

impl Scope {
    pub fn load(conn: &Connection) -> Result<Scope, String> {
        let s = localonly::scope(conn)?;
        let set = |v: Vec<i64>| v.into_iter().collect::<HashSet<_>>();
        let mut sets = HashMap::new();
        sets.insert("doc_pages", set(s.pages));
        sets.insert("strategies", set(s.diagrams));
        sets.insert("doc_images", set(s.images));
        sets.insert("attachments", set(s.files));
        Ok(Scope { sets })
    }

    pub fn none() -> Scope {
        Scope { sets: HashMap::new() }
    }

    pub fn is_local(&self, tbl: &str, key: &str) -> bool {
        if tbl == "settings" {
            return !SYNCED_SETTINGS.contains(&key);
        }
        match (self.sets.get(tbl), key.parse::<i64>()) {
            (Some(set), Ok(id)) => set.contains(&id),
            _ => false,
        }
    }
}

// --- Kennungen --------------------------------------------------------------------------------------------------------

pub fn local_of(conn: &Connection, tbl: &str, uid: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT local_key FROM sync_map WHERE tbl = ?1 AND uid = ?2", params![tbl, uid], |r| r.get(0)).optional().map_err(db_err)
}

pub fn key_params(t: &Table, key: &str) -> Result<Vec<Sql>, String> {
    let bad = || format!("ungültiger Schlüssel „{key}“ für {}", t.local);
    match (t.kind, t.key.len()) {
        (KeyKind::Id, 1) => Ok(vec![Sql::Integer(key.parse().map_err(|_| bad())?)]),
        (KeyKind::Natural, 1) => Ok(vec![Sql::Text(key.to_string())]),
        (KeyKind::Natural, 2) => {
            let (a, b) = key.split_once(':').ok_or_else(bad)?;
            Ok(vec![Sql::Integer(a.parse().map_err(|_| bad())?), Sql::Integer(b.parse().map_err(|_| bad())?)])
        }
        _ => Err(bad()),
    }
}

pub fn key_where(t: &Table) -> String {
    t.key.iter().map(|c| format!("\"{c}\" = ?")).collect::<Vec<_>>().join(" AND ")
}

/// Schlüsselspalte → Wert einer Zeile
pub fn key_values(t: &Table, key: &str) -> Result<HashMap<String, Sql>, String> {
    Ok(t.key.iter().map(|c| c.to_string()).zip(key_params(t, key)?).collect())
}

pub fn exists(conn: &Connection, t: &Table, key: &str) -> Result<bool, String> {
    let p = key_params(t, key)?;
    conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {} WHERE {})", t.local, key_where(t)), params_from_iter(p), |r| r.get(0)).map_err(db_err)
}

/// Die Kennung einer Zeile auf dem Server; wird vergeben, falls es sie noch nicht gibt
pub fn uid_for(conn: &Connection, t: &Table, key: &str) -> Result<String, String> {
    if let Some(u) = track::uid_of(conn, t.local, key)? {
        return Ok(u);
    }
    conn.execute("INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) VALUES (?1, ?2, NULL)", params![t.local, key]).map_err(db_err)?;
    match t.kind {
        KeyKind::Id => {
            conn.execute(&format!("UPDATE sync_map SET uid = {} WHERE tbl = ?1 AND local_key = ?2 AND uid IS NULL", track::UUID_SQL), params![t.local, key]).map_err(db_err)?;
        }
        KeyKind::Natural => {
            let uid = natural_uid(conn, t, key)?;
            conn.execute("UPDATE sync_map SET uid = ?3 WHERE tbl = ?1 AND local_key = ?2 AND uid IS NULL", params![t.local, key, uid]).map_err(db_err)?;
        }
    }
    track::uid_of(conn, t.local, key)?.ok_or_else(|| "Kennung konnte nicht vergeben werden".to_string())
}

/// Aus dem Schlüssel berechnete Kennung (zwei Rechner meinen dieselbe Zeile)
fn natural_uid(conn: &Connection, t: &Table, key: &str) -> Result<String, String> {
    match t.local {
        "settings" => Ok(v5(&format!("settings:{key}"))),
        "assistant_project_files" => {
            let (p, a) = key.split_once(':').ok_or("ungültiger Schlüssel")?;
            let pu = uid_for(conn, track::table("assistant_projects").unwrap(), p)?;
            let au = uid_for(conn, track::table("attachments").unwrap(), a)?;
            Ok(v5(&format!("project_files:{pu}:{au}")))
        }
        other => Err(format!("{other}: keine berechnete Kennung")),
    }
}

// --- Spaltenwerte -----------------------------------------------------------------------------------------------------

pub fn hash_of(v: &Value) -> String {
    let d = Sha256::digest(v.to_string().as_bytes());
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Je Spalte ein kurzer Fingerabdruck des Werts (für „was hat sich seit dem letzten Abgleich geändert“)
pub fn hashes(values: &Row) -> Map<String, Value> {
    values.iter().map(|(k, v)| (k.clone(), Value::String(hash_of(v)))).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn read_local(conn: &Connection, t: &Table, key: &str) -> Result<Option<Vec<(String, Sql)>>, String> {
    let p = key_params(t, key)?;
    let mut stmt = conn.prepare(&format!("SELECT * FROM {} WHERE {}", t.local, key_where(t))).map_err(db_err)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    stmt.query_row(params_from_iter(p), |row| names.iter().enumerate().map(|(i, n)| Ok((n.clone(), row.get::<_, Sql>(i)?))).collect::<Result<Vec<_>, _>>())
        .optional()
        .map_err(db_err)
}

fn local_columns(conn: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")")).map_err(db_err)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1)).map_err(db_err)?;
    rows.collect::<Result<_, _>>().map_err(db_err)
}

// --- Eingebettete Nummern ---------------------------------------------------------------------------------------------

/// Ersetzt die Werte hinter `mark` (z. B. `data-image-id="`) bis zum nächsten Anführungszeichen
fn map_attr(content: &str, mark: &str, f: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(at) = rest.find(mark) {
        out.push_str(&rest[..at + mark.len()]);
        rest = &rest[at + mark.len()..];
        let end = rest.find('"').unwrap_or(rest.len());
        let value = &rest[..end];
        match f(value) {
            Some(new) => out.push_str(&new),
            None => out.push_str(value),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Nummer ⇄ Kennung eines Ziels. `to_wire`: lokale Nummer → UUID, sonst UUID → lokale Nummer.
fn convert_id(conn: &Connection, tbl: &str, value: &str, to_wire: bool) -> Option<String> {
    let t = track::table(tbl)?;
    if to_wire {
        let n: i64 = value.parse().ok()?;
        let key = n.to_string();
        if exists(conn, t, &key).ok()? {
            uid_for(conn, t, &key).ok()
        } else {
            None
        }
    } else {
        local_of(conn, tbl, value).ok().flatten()
    }
}

fn translate_html(conn: &Connection, html: &str, to_wire: bool) -> String {
    let step = html.to_string();
    let step = map_attr(&step, "data-image-id=\"", &mut |v| convert_id(conn, "doc_images", v, to_wire));
    map_attr(&step, "data-file-id=\"", &mut |v| convert_id(conn, "attachments", v, to_wire))
}

fn translate_diagram(conn: &Connection, doc: &str, to_wire: bool) -> String {
    let Ok(mut value) = serde_json::from_str::<Value>(doc) else { return doc.to_string() };
    let mut changed = false;
    if let Some(nodes) = value.get_mut("nodes").and_then(|n| n.as_array_mut()) {
        for node in nodes {
            let Some(link) = node.get_mut("link") else { continue };
            let tbl = match link.get("kind").and_then(|k| k.as_str()) {
                Some("note") => "notes",
                Some("doc") | Some("folder") => "doc_pages",
                _ => continue,
            };
            let current = match link.get("id") {
                Some(Value::Number(n)) if to_wire => n.to_string(),
                Some(Value::String(s)) if !to_wire => s.clone(),
                _ => continue,
            };
            let new = convert_id(conn, tbl, &current, to_wire);
            link["id"] = match (new, to_wire) {
                (Some(u), true) => Value::String(u),
                // Ziel auf diesem Rechner unbekannt (zum Beispiel dort nur lokal): die Oberfläche zeigt einen toten Verweis an
                (Some(n), false) => n.parse::<i64>().map(Value::from).unwrap_or(Value::from(-1)),
                (None, true) => continue,
                (None, false) => Value::from(-1),
            };
            changed = true;
        }
    }
    if changed {
        serde_json::to_string(&value).unwrap_or_else(|_| doc.to_string())
    } else {
        doc.to_string()
    }
}

// --- Lokal → Server ---------------------------------------------------------------------------------------------------

pub struct Blob {
    pub sha: String,
    pub bytes: Vec<u8>,
}

pub struct Wired {
    pub uid: String,
    /// Inhalt der Zeile in der Form des Servers (ohne Verwaltungsspalten und ohne `id`)
    pub values: Row,
    pub blob: Option<Blob>,
}

pub enum Built {
    /// Die Zeile gibt es lokal nicht (mehr)
    Gone,
    /// Sie verweist auf etwas, das nur auf diesem Rechner liegt, und kann nicht ohne dieses Ziel auf den Server
    Skip,
    Row(Wired),
}

fn json_of(v: Sql, as_bool: bool) -> Value {
    match v {
        Sql::Null => Value::Null,
        Sql::Integer(n) if as_bool => Value::Bool(n != 0),
        Sql::Integer(n) => Value::from(n),
        Sql::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        Sql::Text(s) => Value::String(s),
        Sql::Blob(_) => Value::Null,
    }
}

pub fn to_wire(conn: &Connection, t: &Table, key: &str, scope: &Scope) -> Result<Built, String> {
    let spec = spec(t.local);
    let Some(cols) = read_local(conn, t, key)? else { return Ok(Built::Gone) };
    let uid = uid_for(conn, t, key)?;
    let mut values = Row::new();
    let mut data: Option<Vec<u8>> = None;
    for (name, v) in cols {
        if name == "data" {
            if let Sql::Blob(b) = v {
                data = Some(b);
            }
            continue;
        }
        if spec.skip.contains(&name.as_str()) || (t.kind == KeyKind::Id && name == "id") {
            continue;
        }
        if let Some(rf) = spec.refs.iter().find(|rf| rf.col == name) {
            let target = track::table(rf.to).ok_or("unbekannte Zieltabelle")?;
            let wired = match &v {
                Sql::Integer(n) => {
                    let k = n.to_string();
                    if scope.is_local(rf.to, &k) || !exists(conn, target, &k)? {
                        None
                    } else {
                        Some(uid_for(conn, target, &k)?)
                    }
                }
                _ => None,
            };
            match wired {
                Some(u) => {
                    values.insert(name, Value::String(u));
                }
                None if rf.null => {
                    values.insert(name, Value::Null);
                }
                None => return Ok(Built::Skip),
            }
            continue;
        }
        let mut json = json_of(v, spec.bools.contains(&name.as_str()));
        if let (Some(col), Value::String(s)) = (spec.html, &json) {
            if col == name {
                json = Value::String(translate_html(conn, s, true));
            }
        }
        if let (Some(col), Value::String(s)) = (spec.diagram, &json) {
            if col == name {
                json = Value::String(translate_diagram(conn, s, true));
            }
        }
        values.insert(name, json);
    }
    let blob = match (spec.blob, data) {
        (true, Some(bytes)) => {
            let sha = sha256_hex(&bytes);
            values.insert("sha256".into(), Value::String(sha.clone()));
            values.insert("size".into(), Value::from(bytes.len() as i64));
            Some(Blob { sha, bytes })
        }
        _ => None,
    };
    Ok(Built::Row(Wired { uid, values, blob }))
}

// --- Server → lokal ---------------------------------------------------------------------------------------------------

pub enum Applied {
    /// Eingespielt; der lokale Schlüssel der Zeile
    Done(String),
    /// Eingespielt, aber ein leerer Verweis zeigt auf eine Zeile, die hier noch nicht da ist (kommt später im selben Stapel):
    /// danach noch einmal einspielen
    Partial(String),
    /// Ein Verweis zeigt auf etwas, das hier (noch) fehlt, oder die Datei fehlt: nicht eingespielt
    Unresolved(String),
}

fn sql_of(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// Spielt eine Zeile des Servers lokal ein. Ob dabei die Trigger der Warteschlange ansprechen, bestimmt der Aufrufer
/// (`track::applying`). `existing` ist der lokale Schlüssel, falls die Zeile hier schon bekannt ist.
pub fn from_wire(conn: &Connection, t: &Table, server: &Row, existing: Option<&str>, files: &HashMap<String, Vec<u8>>) -> Result<Applied, String> {
    let spec = spec(t.local);
    let local_cols = local_columns(conn, t.local)?;
    let mut set: Vec<(String, Sql)> = Vec::new();
    let mut missing = false;
    for (name, v) in server {
        if META.contains(&name.as_str()) || !local_cols.contains(name) || (t.kind == KeyKind::Id && name == "id") {
            continue;
        }
        if let Some(rf) = spec.refs.iter().find(|rf| rf.col == name) {
            match v {
                Value::String(u) => match local_of(conn, rf.to, u)?.and_then(|k| k.parse::<i64>().ok()) {
                    Some(n) => set.push((name.clone(), Sql::Integer(n))),
                    None if rf.null => {
                        missing = true;
                        set.push((name.clone(), Sql::Null))
                    }
                    None => return Ok(Applied::Unresolved(name.clone())),
                },
                _ if rf.null => set.push((name.clone(), Sql::Null)),
                _ => return Ok(Applied::Unresolved(name.clone())),
            }
            continue;
        }
        let mut sql = sql_of(v);
        if let Sql::Text(s) = &sql {
            if spec.html == Some(name.as_str()) {
                sql = Sql::Text(translate_html(conn, s, false));
            } else if spec.diagram == Some(name.as_str()) {
                sql = Sql::Text(translate_diagram(conn, s, false));
            }
        }
        set.push((name.clone(), sql));
    }
    if spec.blob {
        let sha = server.get("sha256").and_then(|v| v.as_str()).unwrap_or_default();
        match files.get(sha) {
            Some(bytes) => set.push(("data".into(), Sql::Blob(bytes.clone()))),
            None if existing.map(|k| exists(conn, t, k)).transpose()?.unwrap_or(false) => {}
            None => return Ok(Applied::Unresolved("data".into())),
        }
    }

    // Schlüssel
    let key: Option<String> = match t.local {
        "settings" => set.iter().find(|(n, _)| n == "key").and_then(|(_, v)| if let Sql::Text(s) = v { Some(s.clone()) } else { None }),
        "assistant_project_files" => {
            let n = |c: &str| set.iter().find(|(k, _)| k == c).and_then(|(_, v)| if let Sql::Integer(n) = v { Some(*n) } else { None });
            n("project_id").zip(n("attachment_id")).map(|(p, a)| format!("{p}:{a}"))
        }
        _ => existing.map(|s| s.to_string()),
    };
    let present = match &key {
        Some(k) => exists(conn, t, k)?,
        None => false,
    };
    if present {
        let k = key.clone().unwrap();
        let mut sets = Vec::new();
        let mut vals: Vec<Sql> = Vec::new();
        for (n, v) in set {
            sets.push(format!("\"{n}\" = ?"));
            vals.push(v);
        }
        vals.extend(key_params(t, &k)?);
        conn.execute(&format!("UPDATE {} SET {} WHERE {}", t.local, sets.join(", "), key_where(t)), params_from_iter(vals)).map_err(db_err)?;
        return Ok(if missing { Applied::Partial(k) } else { Applied::Done(k) });
    }
    // Neu anlegen. Eine Zeile, die lokal gelöscht wurde, behält ihre alte Nummer (Nummern werden sonst nie wieder vergeben).
    let mut names: Vec<String> = set.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    let mut vals: Vec<Sql> = set.into_iter().map(|(_, v)| v).collect();
    if t.kind == KeyKind::Id {
        if let Some(k) = &key {
            names.push("\"id\"".into());
            vals.push(Sql::Integer(k.parse().map_err(|_| "ungültiger Schlüssel")?));
        }
    }
    let marks = vec!["?"; names.len()].join(", ");
    conn.execute(&format!("INSERT INTO {} ({}) VALUES ({marks})", t.local, names.join(", ")), params_from_iter(vals)).map_err(db_err)?;
    let key = match (t.kind, key) {
        (KeyKind::Id, Some(k)) => k,
        (KeyKind::Id, None) => conn.last_insert_rowid().to_string(),
        (_, Some(k)) => k,
        (_, None) => return Err("Schlüssel der Zeile fehlt".into()),
    };
    Ok(if missing { Applied::Partial(key) } else { Applied::Done(key) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        c
    }

    fn wired(c: &Connection, tbl: &str, key: &str) -> Wired {
        match to_wire(c, track::table(tbl).unwrap(), key, &Scope::none()).unwrap() {
            Built::Row(w) => w,
            _ => panic!("keine Zeile"),
        }
    }

    #[test]
    fn rows_become_server_form_with_uids_and_booleans() {
        let c = conn();
        c.execute("INSERT INTO buckets (name) VALUES ('B')", []).unwrap();
        c.execute("INSERT INTO events (title, starts_at, ends_at) VALUES ('E', '2026-01-01 10:00:00', '2026-01-01 11:00:00')", []).unwrap();
        c.execute("INSERT INTO tasks (bucket_id, event_id, title, done) VALUES (1, 1, 'T', 1)", []).unwrap();
        let t = wired(&c, "tasks", "1");
        assert_eq!(t.values["done"], Value::Bool(true));
        assert_eq!(t.values["show_subtasks"], Value::Bool(false));
        assert_eq!(t.values["bucket_id"], Value::String(wired(&c, "buckets", "1").uid));
        assert_eq!(t.values["event_id"], Value::String(wired(&c, "events", "1").uid));
        assert!(!t.values.contains_key("id"), "die Nummer geht nicht an den Server");
        assert_eq!(t.values["title"], "T");
        assert!(t.values["due_date"].is_null());
    }

    #[test]
    fn local_only_columns_never_go_out() {
        let c = conn();
        c.execute("INSERT INTO doc_pages (title, local_only) VALUES ('P', 1)", []).unwrap();
        c.execute("INSERT INTO strategies (title, doc) VALUES ('D', '{}')", []).unwrap();
        assert!(!wired(&c, "doc_pages", "1").values.contains_key("local_only"));
        assert!(!wired(&c, "strategies", "1").values.contains_key("local_only"));
    }

    #[test]
    fn missing_or_local_targets_become_empty_or_keep_the_row_back() {
        let c = conn();
        c.execute("INSERT INTO doc_pages (title, local_only) VALUES ('Geheim', 1)", []).unwrap();
        c.execute("INSERT INTO assistant_projects (name, doc_id) VALUES ('P', 1)", []).unwrap();
        let scope = Scope::load(&c).unwrap();
        // doc_id darf leer sein: das Projekt geht ohne Seite hinaus
        match to_wire(&c, track::table("assistant_projects").unwrap(), "1", &scope).unwrap() {
            Built::Row(w) => assert!(w.values["doc_id"].is_null()),
            _ => panic!(),
        }
        // Ein Anhang, den nur lokale Seiten brauchen, ist lokal; eine Verknüpfung zu ihm kann nicht hinaus
        c.execute("INSERT INTO doc_pages (title, content, local_only) VALUES ('Lokal', '<p data-file-id=\"1\"></p>', 1)", []).unwrap();
        c.execute("INSERT INTO attachments (name, size, data) VALUES ('a', 1, x'01')", []).unwrap();
        let scope = Scope::load(&c).unwrap();
        assert!(scope.is_local("attachments", "1"));
        c.execute("DELETE FROM assistant_projects", []).unwrap();
        c.execute("INSERT INTO assistant_projects (name) VALUES ('Q')", []).unwrap();
        c.execute("INSERT INTO assistant_project_files (project_id, attachment_id) VALUES (2, 1)", []).unwrap();
        let scope = Scope::load(&c).unwrap();
        assert!(!scope.is_local("attachments", "1"), "eine Projektdatei zählt als gemeinsam genutzt: der Anhang bleibt synchronisiert");
    }

    #[test]
    fn embedded_ids_in_html_and_diagrams_are_translated_both_ways() {
        let c = conn();
        c.execute("INSERT INTO doc_images (mime, data) VALUES ('image/png', x'0102')", []).unwrap();
        c.execute("INSERT INTO attachments (name, size, data) VALUES ('a.txt', 1, x'00')", []).unwrap();
        c.execute("INSERT INTO doc_pages (title) VALUES ('Ziel')", []).unwrap();
        let html = "<p><img data-image-id=\"1\" src=\"x\"><a data-file-id=\"1\">a</a><img data-image-id=\"99\"></p>";
        c.execute("INSERT INTO notes (title, content) VALUES ('N', ?1)", [html]).unwrap();
        let doc = r##"{"nodes":[{"id":"a","link":{"kind":"doc","id":1,"url":""}},{"id":"b","link":{"kind":"url","id":null,"url":"https://x.y"}},{"id":"c","link":{"kind":"note","id":1,"url":""}}],"edges":[]}"##;
        c.execute("INSERT INTO strategies (title, doc) VALUES ('D', ?1)", [doc]).unwrap();

        let image_uid = wired(&c, "doc_images", "1").uid;
        let file_uid = wired(&c, "attachments", "1").uid;
        let page_uid = wired(&c, "doc_pages", "1").uid;
        let note_uid = wired(&c, "notes", "1").uid;

        let n = wired(&c, "notes", "1");
        let sent = n.values["content"].as_str().unwrap().to_string();
        assert!(sent.contains(&format!("data-image-id=\"{image_uid}\"")) && sent.contains(&format!("data-file-id=\"{file_uid}\"")), "{sent}");
        assert!(sent.contains("data-image-id=\"99\""), "unbekannte Nummern bleiben: {sent}");

        let d = wired(&c, "strategies", "1");
        let sent_doc: Value = serde_json::from_str(d.values["doc"].as_str().unwrap()).unwrap();
        assert_eq!(sent_doc["nodes"][0]["link"]["id"], Value::String(page_uid.clone()));
        assert_eq!(sent_doc["nodes"][1]["link"]["id"], Value::Null, "Adressen haben keine Nummer");
        assert_eq!(sent_doc["nodes"][2]["link"]["id"], Value::String(note_uid));

        // zurück: gleiche Datenbank, Zeilen als Server-Zeilen einspielen
        let mut server = n.values.clone();
        server.insert("id".into(), Value::String(n.uid.clone()));
        assert!(matches!(from_wire(&c, track::table("notes").unwrap(), &server, Some("1"), &HashMap::new()).unwrap(), Applied::Done(k) if k == "1"));
        let back: String = c.query_row("SELECT content FROM notes WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(back, html);

        let mut server = d.values.clone();
        server.insert("id".into(), Value::String(d.uid.clone()));
        from_wire(&c, track::table("strategies").unwrap(), &server, Some("1"), &HashMap::new()).unwrap();
        let back: String = c.query_row("SELECT doc FROM strategies WHERE id = 1", [], |r| r.get(0)).unwrap();
        let back: Value = serde_json::from_str(&back).unwrap();
        assert_eq!(back["nodes"][0]["link"]["id"], 1);
        assert_eq!(back["nodes"][2]["link"]["id"], 1);
    }

    #[test]
    fn files_carry_checksum_and_size_and_need_their_bytes_to_arrive() {
        let c = conn();
        c.execute("INSERT INTO doc_images (mime, data) VALUES ('image/png', x'010203')", []).unwrap();
        let w = wired(&c, "doc_images", "1");
        let sha = sha256_hex(&[1, 2, 3]);
        assert_eq!(w.values["sha256"], Value::String(sha.clone()));
        assert_eq!(w.values["size"], 3);
        assert!(!w.values.contains_key("data"));
        assert_eq!(w.blob.as_ref().unwrap().bytes, vec![1, 2, 3]);

        // anderer Rechner: Zeile ohne Bytes lässt sich nicht einspielen, mit Bytes schon
        let other = conn();
        let mut server = w.values.clone();
        server.insert("id".into(), Value::String(w.uid));
        let t = track::table("doc_images").unwrap();
        assert!(matches!(from_wire(&other, t, &server, None, &HashMap::new()).unwrap(), Applied::Unresolved(_)));
        let files = HashMap::from([(sha, vec![1u8, 2, 3])]);
        assert!(matches!(from_wire(&other, t, &server, None, &files).unwrap(), Applied::Done(_)));
        let data: Vec<u8> = other.query_row("SELECT data FROM doc_images", [], |r| r.get(0)).unwrap();
        assert_eq!(data, vec![1, 2, 3]);
    }

    #[test]
    fn natural_keys_get_the_same_uid_on_every_computer() {
        let a = conn();
        let b = conn();
        a.execute("INSERT INTO settings (key, value) VALUES ('profile_first_name', 'A')", []).unwrap();
        b.execute("INSERT INTO settings (key, value) VALUES ('profile_first_name', 'B')", []).unwrap();
        assert_eq!(wired(&a, "settings", "profile_first_name").uid, wired(&b, "settings", "profile_first_name").uid);
        assert!(Scope::none().is_local("settings", "assistant_claude_path"), "Rechnerbezogenes bleibt hier");
        assert!(!Scope::none().is_local("settings", "profile_first_name"));
    }

    #[test]
    fn project_files_uid_follows_project_and_attachment_uids() {
        let a = conn();
        a.execute("INSERT INTO assistant_projects (name) VALUES ('P')", []).unwrap();
        a.execute("INSERT INTO attachments (name, size, data) VALUES ('x', 1, x'01')", []).unwrap();
        a.execute("INSERT INTO assistant_project_files (project_id, attachment_id) VALUES (1, 1)", []).unwrap();
        let w = wired(&a, "assistant_project_files", "1:1");
        let (p, f) = (wired(&a, "assistant_projects", "1").uid, wired(&a, "attachments", "1").uid);
        assert_eq!(w.uid, v5(&format!("project_files:{p}:{f}")));
        assert_eq!(w.values["project_id"], Value::String(p));
        assert_eq!(w.values["attachment_id"], Value::String(f));
    }

    #[test]
    fn applying_unknown_parents_is_reported_instead_of_guessed() {
        let c = conn();
        let mut server = Row::new();
        server.insert("task_id".into(), Value::String("00000000-0000-4000-8000-000000000001".into()));
        server.insert("title".into(), "S".into());
        let t = track::table("subtasks").unwrap();
        assert!(matches!(from_wire(&c, t, &server, None, &HashMap::new()).unwrap(), Applied::Unresolved(col) if col == "task_id"));
        let n: i64 = c.query_row("SELECT COUNT(*) FROM subtasks", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn a_locally_deleted_row_comes_back_under_its_old_number() {
        let c = conn();
        c.execute("INSERT INTO buckets (name) VALUES ('Alt')", []).unwrap();
        c.execute("DELETE FROM buckets WHERE id = 1", []).unwrap();
        let mut server = Row::new();
        server.insert("name".into(), "Zurück".into());
        server.insert("position".into(), 0.into());
        server.insert("created_at".into(), "2026-01-01 00:00:00".into());
        server.insert("color".into(), "".into());
        let t = track::table("buckets").unwrap();
        assert!(matches!(from_wire(&c, t, &server, Some("1"), &HashMap::new()).unwrap(), Applied::Done(k) if k == "1"));
        let name: String = c.query_row("SELECT name FROM buckets WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Zurück");
    }
}
