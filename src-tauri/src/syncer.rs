//! Abgleich mit Supabase: Senden, Holen und was bei Zusammentreffen passiert.
//!
//! Grundsatz: **Das Holen überschreibt nie eine lokale Änderung, die noch nicht gesendet ist.** Zeilen mit offener Änderung
//! (`sync_dirty`) werden beim Holen übergangen; ihre Änderung geht beim nächsten Senden an den Server, der dann entscheidet:
//! passt die Fassung (`base_rev`), wird übernommen; sonst werden bei `merge` nur die geänderten Spalten eingearbeitet,
//! und wo das nicht geht (Notizen, Seiten, Diagramme), bleibt die Fassung des Servers und die eigene wird als Kopie gesichert.
//! Bearbeiten schlägt Löschen. Siehe `supabase/README.md`.
//!
//! Ablauf von [`sync`]: holen, senden, und noch einmal, bis nichts mehr passiert. Die Datenbank ist nur kurz gesperrt; das Netz wird
//! ohne Sperre angesprochen. Was während einer Anfrage lokal geändert wird, geht nicht verloren: nach der Antwort wird die
//! Zeile mit dem Gesendeten verglichen und bleibt bei Abweichung in der Warteschlange.

#![allow(dead_code)] // wird von der Oberfläche verwendet (Schritt 2d)

use crate::track::{self, Table};
use crate::wire::{self, Applied, Blob, Built, Row, Scope, META};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

// --- Schnittstelle zum Server -----------------------------------------------------------------------------------------

/// Eine Änderung für `sync_push`
#[derive(Debug, Clone)]
pub struct Change {
    pub tbl: String,
    pub id: String,
    pub base_rev: Option<i64>,
    pub full: Option<Row>,
    pub patch: Row,
    pub merge: bool,
    pub deleted: bool,
}

/// Antwort des Servers auf eine Änderung
#[derive(Debug, Clone)]
pub struct Outcome {
    pub status: String,
    pub rev: Option<i64>,
    pub row: Option<Row>,
    pub error: Option<String>,
}

pub struct Page {
    /// (Tabelle auf dem Server, ganze Zeile mit Verwaltungsspalten)
    pub rows: Vec<(String, Row)>,
    pub next: i64,
    pub more: bool,
}

pub trait Remote {
    fn push(&self, device: &str, device_name: &str, changes: &[Change]) -> Result<Vec<Outcome>, String>;
    fn pull(&self, since: i64, limit: i64) -> Result<Page, String>;
    /// Legt die Datei im Storage ab (unter ihrer Prüfsumme); schon Vorhandenes ist kein Fehler
    fn upload(&self, sha: &str, bytes: &[u8]) -> Result<(), String>;
    fn download(&self, sha: &str) -> Result<Vec<u8>, String>;
}

// --- Ergebnis ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Report {
    /// Zeilen, die der Server übernommen hat
    pub sent: usize,
    /// Zeilen des Servers, die hier eingespielt wurden
    pub received: usize,
    /// Zusammengeführt mit einer Änderung eines anderen Rechners (verschiedene Spalten)
    pub merged: usize,
    /// Eigene Fassungen, die als Kopie gesichert wurden, weil ein anderer Rechner dieselbe Seite/Notiz/dasselbe Diagramm geändert hat
    pub copies: usize,
    /// Zeilen mit offener lokaler Änderung, die beim Holen unangetastet blieben oder gegen eine Löschung behalten wurden
    pub kept: usize,
    /// Zeilen des Servers, die noch nicht eingespielt werden konnten (Eltern fehlen)
    pub unresolved: usize,
    pub errors: Vec<String>,
    /// Änderungen, die noch auf das Senden warten
    pub pending: i64,
}

// --- Zustand ----------------------------------------------------------------------------------------------------------

pub fn state_get(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| r.get(0)).optional().map_err(db_err)
}

pub fn state_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute("INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", params![key, value]).map_err(db_err)?;
    Ok(())
}

fn state_int(conn: &Connection, key: &str) -> Result<i64, String> {
    Ok(state_get(conn, key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Kennung dieses Rechners für den Server (bleibt in der Datei, ein zurückgespieltes Backup behält sie)
pub fn device_id(conn: &Connection) -> Result<String, String> {
    if let Some(id) = state_get(conn, "device_id")? {
        return Ok(id);
    }
    let id: String = conn.query_row(&format!("SELECT {}", track::UUID_SQL), [], |r| r.get(0)).map_err(db_err)?;
    state_set(conn, "device_id", &id)?;
    Ok(id)
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default()
}

fn map_state(conn: &Connection, t: &Table, key: &str) -> Result<(Option<i64>, Option<Row>), String> {
    let got: Option<(Option<i64>, Option<String>)> =
        conn.query_row("SELECT rev, base FROM sync_map WHERE tbl = ?1 AND local_key = ?2", params![t.local, key], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
    Ok(match got {
        Some((rev, base)) => (rev, base.and_then(|b| serde_json::from_str::<Value>(&b).ok()).and_then(|v| v.as_object().cloned())),
        None => (None, None),
    })
}

fn set_map(conn: &Connection, t: &Table, key: &str, uid: &str, rev: Option<i64>, values: Option<&Row>) -> Result<(), String> {
    let base = values.map(|v| Value::Object(wire::hashes(v)).to_string());
    conn.execute("DELETE FROM sync_map WHERE tbl = ?1 AND uid = ?2 AND local_key <> ?3", params![t.local, uid, key]).map_err(db_err)?;
    conn.execute(
        "INSERT INTO sync_map (tbl, local_key, uid, rev, base) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (tbl, local_key) DO UPDATE SET uid = excluded.uid, rev = excluded.rev, base = excluded.base",
        params![t.local, key, uid, rev, base],
    )
    .map_err(db_err)?;
    Ok(())
}

fn dirty_op(conn: &Connection, t: &Table, key: &str) -> Result<Option<bool>, String> {
    let op: Option<String> = conn.query_row("SELECT op FROM sync_dirty WHERE tbl = ?1 AND local_key = ?2", params![t.local, key], |r| r.get(0)).optional().map_err(db_err)?;
    Ok(op.map(|o| o == "delete"))
}

fn mark(conn: &Connection, t: &Table, key: &str, delete: bool) -> Result<(), String> {
    clear_dirty(conn, t, key)?;
    conn.execute("INSERT INTO sync_dirty (tbl, local_key, op) VALUES (?1, ?2, ?3)", params![t.local, key, if delete { "delete" } else { "upsert" }]).map_err(db_err)?;
    Ok(())
}

fn clear_dirty(conn: &Connection, t: &Table, key: &str) -> Result<(), String> {
    conn.execute("DELETE FROM sync_dirty WHERE tbl = ?1 AND local_key = ?2", params![t.local, key]).map_err(db_err)?;
    Ok(())
}

/// Inhalt einer Zeile des Servers ohne Verwaltungsspalten
fn app_cols(server: &Row) -> Row {
    server.iter().filter(|(k, _)| !META.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn changed_cols(values: &Row, base: Option<&Row>) -> Row {
    values
        .iter()
        .filter(|(k, v)| base.and_then(|b| b.get(*k)).and_then(|h| h.as_str()) != Some(wire::hash_of(v).as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn text(row: &Row, col: &str) -> Option<String> {
    row.get(col).and_then(|v| v.as_str()).map(|s| s.to_string())
}

/// Reihenfolge beim Senden: Eltern vor Kindern, Dateien vor den Seiten, die sie einbetten
const SEND_ORDER: [&str; 14] = [
    "buckets", "events", "tasks", "subtasks", "doc_images", "attachments", "notes", "doc_pages", "strategies", "assistant_projects", "assistant_project_files", "plans", "plan_steps", "settings",
];

fn ordered_tables() -> Vec<&'static Table> {
    SEND_ORDER.iter().filter_map(|n| track::table(n)).collect()
}

fn lock<'a>(db: &'a Mutex<Connection>) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    db.lock().map_err(|_| "Datenbank ist gesperrt".to_string())
}

// --- Wahrheit über eine Zeile -----------------------------------------------------------------------------------------

/// Stellt die Warteschlange einer Zeile nach dem aktuellen Stand her: offen, wenn sie vom bekannten Serverstand abweicht
/// (oder nie gesendet wurde), sonst nicht. Eine gelöschte oder lokal gewordene Zeile, die der Server kennt, wird zur Löschung.
fn settle(conn: &Connection, t: &Table, key: &str, scope: &Scope) -> Result<(), String> {
    let (rev, base) = map_state(conn, t, key)?;
    let gone = !wire::exists(conn, t, key)?;
    if gone || scope.is_local(t.local, key) {
        if rev.is_some() {
            mark(conn, t, key, true)?;
        } else {
            clear_dirty(conn, t, key)?;
            if gone {
                conn.execute("DELETE FROM sync_map WHERE tbl = ?1 AND local_key = ?2", params![t.local, key]).map_err(db_err)?;
            }
        }
        return Ok(());
    }
    match wire::to_wire(conn, t, key, scope)? {
        Built::Row(w) => {
            if rev.is_none() || !changed_cols(&w.values, base.as_ref()).is_empty() {
                mark(conn, t, key, false)?;
            } else {
                clear_dirty(conn, t, key)?;
            }
        }
        _ => clear_dirty(conn, t, key)?,
    }
    Ok(())
}

/// Gleicht die Warteschlange mit dem ab, was „nur lokal“ ist: Was lokal wurde, aber dem Server bekannt ist, wird gelöscht;
/// was wieder synchronisiert wird, geht neu hinaus. Deckt auch Zeilen ab, die die Trigger nicht kannten (Backup).
fn reconcile_scope(conn: &Connection, scope: &Scope) -> Result<(), String> {
    for t in ordered_tables() {
        let keys: Vec<String> = {
            let mut stmt = conn.prepare(&format!("SELECT {} FROM {}", track::key_sql(t, t.local), t.local)).map_err(db_err)?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
            rows.collect::<Result<_, _>>().map_err(db_err)?
        };
        for key in keys {
            let (rev, _) = map_state(conn, t, &key)?;
            let dirty = dirty_op(conn, t, &key)?;
            if scope.is_local(t.local, &key) {
                if rev.is_some() && dirty != Some(true) {
                    mark(conn, t, &key, true)?;
                } else if rev.is_none() && dirty.is_some() {
                    clear_dirty(conn, t, &key)?;
                }
            } else if rev.is_none() && dirty.is_none() {
                mark(conn, t, &key, false)?;
            }
        }
    }
    Ok(())
}

// --- Senden -----------------------------------------------------------------------------------------------------------

struct Prepared {
    t: &'static Table,
    key: String,
    delete: bool,
    /// was gesendet wird (ganze Zeile); leer bei Löschung
    sent: Row,
    blob: Option<Blob>,
    change: Change,
}

fn prepare(conn: &Connection) -> Result<Vec<Prepared>, String> {
    let scope = Scope::load(conn)?;
    reconcile_scope(conn, &scope)?;
    let dirty = track::pending(conn)?;
    let mut out: Vec<Prepared> = Vec::new();
    for t in ordered_tables() {
        let mut creates_and_updates: Vec<Prepared> = Vec::new();
        for d in dirty.iter().filter(|d| d.tbl == t.local) {
            let key = &d.local_key;
            let (rev, base) = map_state(conn, t, key)?;
            let gone = !wire::exists(conn, t, key)?;
            if d.delete || gone || scope.is_local(t.local, key) {
                match (rev, track::uid_of(conn, t.local, key)?) {
                    (Some(rev), Some(uid)) => out.push(Prepared {
                        t,
                        key: key.clone(),
                        delete: true,
                        sent: Row::new(),
                        blob: None,
                        change: Change { tbl: t.server.into(), id: uid, base_rev: Some(rev), full: None, patch: Row::new(), merge: false, deleted: true },
                    }),
                    _ => settle(conn, t, key, &scope)?,
                }
                continue;
            }
            match wire::to_wire(conn, t, key, &scope)? {
                Built::Row(w) => {
                    let spec = wire::spec(t.local);
                    let (patch, merge) = if rev.is_none() { (w.values.clone(), false) } else { (changed_cols(&w.values, base.as_ref()), spec.merge) };
                    if rev.is_some() && patch.is_empty() {
                        clear_dirty(conn, t, key)?;
                        continue;
                    }
                    creates_and_updates.push(Prepared {
                        t,
                        key: key.clone(),
                        delete: false,
                        sent: w.values.clone(),
                        blob: w.blob,
                        change: Change { tbl: t.server.into(), id: w.uid, base_rev: rev, full: Some(w.values), patch, merge, deleted: false },
                    });
                }
                _ => clear_dirty(conn, t, key)?,
            }
        }
        out.extend(order_within_table(t, creates_and_updates));
    }
    Ok(out)
}

/// Innerhalb einer Tabelle zuerst die Zeilen, auf die andere derselben Tabelle verweisen (Ordner vor Seiten). Verweisen zwei
/// im Kreis aufeinander (zwei Buckets mit „nach Erledigen verschieben“), geht der Verweis der einen zunächst leer hinaus und
/// folgt im nächsten Durchgang.
fn order_within_table(t: &Table, items: Vec<Prepared>) -> Vec<Prepared> {
    let Some(col) = wire::spec(t.local).refs.iter().find(|r| r.to == t.local).map(|r| r.col) else { return items };
    let index: HashMap<String, usize> = items.iter().enumerate().filter(|(_, p)| p.change.base_rev.is_none()).map(|(i, p)| (p.change.id.clone(), i)).collect();
    let dep = |i: usize| -> Option<usize> { text(items[i].change.full.as_ref()?, col).and_then(|u| index.get(&u).copied()).filter(|d| *d != i) };
    let mut order: Vec<usize> = Vec::new();
    let mut state = vec![0u8; items.len()]; // 0 offen, 1 in Arbeit, 2 fertig
    let mut cut: HashSet<usize> = HashSet::new();
    for start in 0..items.len() {
        let mut chain = vec![start];
        while let Some(&i) = chain.last() {
            if state[i] == 2 {
                chain.pop();
                continue;
            }
            state[i] = 1;
            match dep(i) {
                Some(d) if state[d] == 0 => chain.push(d),
                Some(d) if state[d] == 1 => {
                    cut.insert(i);
                    state[i] = 2;
                    order.push(i);
                    chain.pop();
                }
                _ => {
                    state[i] = 2;
                    order.push(i);
                    chain.pop();
                }
            }
        }
    }
    let mut slots: Vec<Option<Prepared>> = items.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|i| {
            let mut p = slots[i].take()?;
            if cut.contains(&i) {
                p.sent.insert(col.into(), Value::Null);
                if let Some(f) = p.change.full.as_mut() {
                    f.insert(col.into(), Value::Null);
                }
                p.change.patch.insert(col.into(), Value::Null);
            }
            Some(p)
        })
        .collect()
}

fn push_all(db: &Mutex<Connection>, remote: &dyn Remote, report: &mut Report) -> Result<(), String> {
    let (device, name) = {
        let c = lock(db)?;
        (device_id(&c)?, device_name())
    };
    let mut seen_errors: HashSet<String> = report.errors.iter().cloned().collect();
    for _ in 0..6 {
        let prepared = prepare(&*lock(db)?)?;
        if prepared.is_empty() {
            return Ok(());
        }
        let mut uploaded: HashSet<&str> = HashSet::new();
        for p in &prepared {
            if let Some(b) = &p.blob {
                if uploaded.insert(b.sha.as_str()) {
                    remote.upload(&b.sha, &b.bytes)?;
                }
            }
        }
        let mut progress = 0;
        for chunk in prepared.chunks(200) {
            let changes: Vec<Change> = chunk.iter().map(|p| p.change.clone()).collect();
            let outcomes = remote.push(&device, &name, &changes)?;
            if outcomes.len() != chunk.len() {
                return Err("Der Server hat nicht zu jeder Änderung geantwortet".into());
            }
            let c = lock(db)?;
            let scope = Scope::load(&c)?;
            for (p, o) in chunk.iter().zip(outcomes) {
                if absorb(&c, p, o, &scope, report, &mut seen_errors)? {
                    progress += 1;
                }
            }
        }
        if progress == 0 {
            return Ok(());
        }
    }
    Ok(())
}

/// Arbeitet die Antwort des Servers zu einer Änderung ein. `true`, wenn sie erledigt ist.
fn absorb(conn: &Connection, p: &Prepared, o: Outcome, scope: &Scope, report: &mut Report, seen: &mut HashSet<String>) -> Result<bool, String> {
    let (t, key) = (p.t, p.key.as_str());
    let uid = p.change.id.as_str();
    match (o.status.as_str(), p.delete) {
        ("ok", true) | ("resurrected", true) => {
            set_map(conn, t, key, uid, None, None)?;
            settle(conn, t, key, scope)?;
            report.sent += 1;
            Ok(true)
        }
        ("ok", false) | ("resurrected", false) => {
            set_map(conn, t, key, uid, o.rev, Some(&p.sent))?;
            settle(conn, t, key, scope)?;
            report.sent += 1;
            Ok(true)
        }
        ("merged", false) => {
            let server = o.row.as_ref().ok_or("merged ohne Zeile")?;
            let srv = app_cols(server);
            let now = match wire::to_wire(conn, t, key, scope)? {
                Built::Row(w) => Some(w.values),
                _ => None,
            };
            if let Some(now) = now {
                // Spalten, die seit dem Senden nicht noch einmal lokal geändert wurden, übernehmen den Stand des Servers
                let mut hybrid = srv.clone();
                for (col, v) in &now {
                    let untouched = p.sent.get(col).map(|s| wire::hash_of(s) == wire::hash_of(v)).unwrap_or(false);
                    if !untouched {
                        hybrid.insert(col.clone(), v.clone());
                    }
                }
                track::applying(conn, |c| wire::from_wire(c, t, &hybrid, Some(key), &HashMap::new()).map(|_| ()))?;
            }
            set_map(conn, t, key, uid, server.get("sync_rev").and_then(|v| v.as_i64()), Some(&srv))?;
            settle(conn, t, key, scope)?;
            report.merged += 1;
            report.sent += 1;
            Ok(true)
        }
        ("conflict", false) => {
            let server = o.row.as_ref().ok_or("conflict ohne Zeile")?;
            let srv = app_cols(server);
            let local = match wire::to_wire(conn, t, key, scope)? {
                Built::Row(w) => Some(w.values),
                _ => None,
            };
            if let Some(local) = local {
                let differs = local.iter().any(|(k, v)| srv.get(k).map(wire::hash_of) != Some(wire::hash_of(v)));
                let is_folder = local.get("kind").and_then(|k| k.as_str()) == Some("folder");
                if differs && !is_folder && !wire::spec(t.local).merge {
                    save_copy(conn, t, local)?;
                    report.copies += 1;
                }
            }
            track::applying(conn, |c| wire::from_wire(c, t, &srv, Some(key), &HashMap::new()).map(|_| ()))?;
            set_map(conn, t, key, uid, server.get("sync_rev").and_then(|v| v.as_i64()), Some(&srv))?;
            settle(conn, t, key, scope)?;
            Ok(true)
        }
        ("conflict", true) => {
            // Inzwischen woanders bearbeitet: Bearbeiten schlägt Löschen, die Zeile kommt zurück
            let server = o.row.as_ref().ok_or("conflict ohne Zeile")?;
            let srv = app_cols(server);
            track::applying(conn, |c| wire::from_wire(c, t, &srv, Some(key), &HashMap::new()).map(|_| ()))?;
            set_map(conn, t, key, uid, server.get("sync_rev").and_then(|v| v.as_i64()), Some(&srv))?;
            settle(conn, t, key, scope)?;
            report.kept += 1;
            Ok(true)
        }
        ("error", _) => {
            let msg = o.error.unwrap_or_else(|| "unbekannter Fehler".into());
            let line = format!("{}: {msg}", t.local);
            if seen.insert(line.clone()) {
                report.errors.push(line);
            }
            Ok(false)
        }
        (other, _) => Err(format!("Unbekannte Antwort des Servers: {other}")),
    }
}

/// Die eigene Fassung als neue Zeile sichern (löst den normalen Abgleich aus: sie geht als neue Zeile an den Server)
fn save_copy(conn: &Connection, t: &Table, mut values: Row) -> Result<(), String> {
    let stamp: String = conn.query_row("SELECT strftime('%d.%m.%Y %H:%M', 'now', 'localtime')", [], |r| r.get(0)).map_err(db_err)?;
    let title = text(&values, "title").unwrap_or_default();
    values.insert("title".into(), Value::String(format!("{title} (Konflikt vom {stamp})")));
    wire::from_wire(conn, t, &values, None, &HashMap::new())?;
    Ok(())
}

// --- Holen ------------------------------------------------------------------------------------------------------------

/// Gibt es unter dieser Zeile (über Verweise) noch nicht gesendete Änderungen?
fn has_dirty_descendant(conn: &Connection, t: &Table, key: &str, seen: &mut HashSet<(String, String)>) -> Result<bool, String> {
    if !seen.insert((t.local.to_string(), key.to_string())) {
        return Ok(false);
    }
    let parent_ids = wire::key_values(t, key)?;
    for child in track::tables() {
        let mut stmt = conn.prepare(&format!("PRAGMA foreign_key_list(\"{}\")", child.local)).map_err(db_err)?;
        let fks: Vec<(String, String, String)> =
            stmt.query_map([], |r| Ok((r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))).map_err(db_err)?.collect::<Result<_, _>>().map_err(db_err)?;
        for (to_table, from, to) in fks {
            if to_table != t.local || !parent_ids.contains_key(&to) {
                continue;
            }
            let value = parent_ids[&to].clone();
            let keys: Vec<String> = {
                let mut q = conn.prepare(&format!("SELECT {} FROM {} WHERE \"{from}\" = ?1", track::key_sql(child, child.local), child.local)).map_err(db_err)?;
                let rows = q.query_map([value], |r| r.get::<_, String>(0)).map_err(db_err)?;
                rows.collect::<Result<_, _>>().map_err(db_err)?
            };
            for k in keys {
                if dirty_op(conn, child, &k)? == Some(false) || has_dirty_descendant(conn, child, &k, seen)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

enum Live {
    /// nichts zu tun (schon vorhanden, lokal offen, nur lokal, nicht abgeglichene Einstellung)
    Skipped,
    Applied,
    /// Eingespielt, aber ein leerer Verweis soll später noch gesetzt werden
    Partial,
    Unresolved,
}

/// Eine Zeile des Servers einspielen, ohne lokale Änderungen anzutasten
fn apply_live(conn: &Connection, t: &Table, server: &Row, files: &HashMap<String, Vec<u8>>, scope: &Scope, report: &mut Report) -> Result<Live, String> {
    let uid = text(server, "id").ok_or("Zeile ohne id")?;
    let rev = server.get("sync_rev").and_then(|v| v.as_i64()).unwrap_or(0);
    let srv = app_cols(server);
    if t.local == "settings" && !text(&srv, "key").map(|k| wire::SYNCED_SETTINGS.contains(&k.as_str())).unwrap_or(false) {
        return Ok(Live::Skipped);
    }
    let known = wire::local_of(conn, t.local, &uid)?;
    if let Some(k) = &known {
        let (have, _) = map_state(conn, t, k)?;
        if scope.is_local(t.local, k) && wire::exists(conn, t, k)? {
            return Ok(Live::Skipped); // hier als „nur auf diesem Rechner“ markiert: der Server überschreibt es nicht
        }
        if have.map(|h| h >= rev).unwrap_or(false) && wire::exists(conn, t, k)? {
            return Ok(Live::Skipped); // schon vorhanden (Echo der eigenen Änderung oder Überlappung)
        }
        if dirty_op(conn, t, k)?.is_some() {
            report.kept += 1; // lokale Änderung offen: nicht überschreiben
            return Ok(Live::Skipped);
        }
    }
    let applied = track::applying(conn, |c| {
        let r = wire::from_wire(c, t, &srv, known.as_deref(), files)?;
        if let Applied::Done(key) | Applied::Partial(key) = &r {
            set_map(c, t, key, &uid, Some(rev), Some(&srv))?;
            if matches!(t.local, "doc_images" | "attachments") {
                repair_embedded(c, t, key, &uid)?;
            }
        }
        Ok(r)
    })?;
    match applied {
        Applied::Done(_) => {
            report.received += 1;
            Ok(Live::Applied)
        }
        Applied::Partial(_) => {
            report.received += 1;
            Ok(Live::Partial)
        }
        Applied::Unresolved(_) => {
            report.unresolved += 1;
            Ok(Live::Unresolved)
        }
    }
}

/// Eine Seite oder Notiz, die vor dem Bild angekommen ist, trägt noch dessen UUID: jetzt die lokale Nummer einsetzen
fn repair_embedded(conn: &Connection, t: &Table, key: &str, uid: &str) -> Result<(), String> {
    let attr = if t.local == "doc_images" { "data-image-id" } else { "data-file-id" };
    for table in ["notes", "doc_pages"] {
        conn.execute(
            &format!("UPDATE {table} SET content = replace(content, ?1, ?2) WHERE content LIKE ?3"),
            params![format!("{attr}=\"{uid}\""), format!("{attr}=\"{key}\""), format!("%{uid}%")],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

fn apply_tombstone(conn: &Connection, t: &Table, server: &Row, report: &mut Report) -> Result<(), String> {
    let Some(uid) = text(server, "id") else { return Ok(()) };
    let rev = server.get("sync_rev").and_then(|v| v.as_i64()).unwrap_or(0);
    let Some(key) = wire::local_of(conn, t.local, &uid)? else { return Ok(()) };
    if map_state(conn, t, &key)?.0.is_none() && dirty_op(conn, t, &key)?.is_none() {
        return Ok(()); // dem Server ist hier schon als gelöscht bekannt (eigene Löschung oder lokal gewordene Zeile)
    }
    if !wire::exists(conn, t, &key)? {
        if dirty_op(conn, t, &key)?.is_none() {
            conn.execute("DELETE FROM sync_map WHERE tbl = ?1 AND local_key = ?2", params![t.local, key]).map_err(db_err)?;
        }
        return Ok(());
    }
    let edited = dirty_op(conn, t, &key)? == Some(false);
    let busy_below = !edited && has_dirty_descendant(conn, t, &key, &mut HashSet::new())?;
    if edited || busy_below {
        // Bearbeiten schlägt Löschen: die Zeile bleibt und geht beim nächsten Senden wieder hinaus
        // Ohne bekannten Stand geht beim Senden die ganze Zeile hinaus; der Server stellt sie wieder her
        conn.execute("UPDATE sync_map SET rev = ?3, base = NULL WHERE tbl = ?1 AND local_key = ?2", params![t.local, key, rev]).map_err(db_err)?;
        mark(conn, t, &key, false)?;
        report.kept += 1;
        return Ok(());
    }
    track::applying(conn, |c| {
        c.execute(&format!("DELETE FROM {} WHERE {}", t.local, wire::key_where(t)), rusqlite::params_from_iter(wire::key_params(t, &key)?)).map_err(db_err)?;
        c.execute("DELETE FROM sync_map WHERE tbl = ?1 AND local_key = ?2", params![t.local, key]).map_err(db_err)?;
        clear_dirty(c, t, &key)
    })?;
    report.received += 1;
    Ok(())
}

fn pull_all(db: &Mutex<Connection>, remote: &dyn Remote, report: &mut Report) -> Result<(), String> {
    let mut since = {
        let c = lock(db)?;
        let cursor = state_int(&c, "cursor")?;
        let retry = state_int(&c, "retry_from")?;
        let start = (cursor - 100).max(0);
        if retry > 0 { start.min(retry - 1) } else { start }.max(0)
    };
    let mut lowest_unresolved: Option<i64> = None;
    loop {
        let page = remote.pull(since, 500)?;
        // Dateien, die zum Einspielen gebraucht werden, ohne Sperre der Datenbank holen
        let wanted: Vec<String> = {
            let c = lock(db)?;
            wanted_files(&c, &page)?
        };
        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        for sha in wanted {
            files.insert(sha.clone(), remote.download(&sha)?);
        }
        let c = lock(db)?;
        let tx = c.unchecked_transaction().map_err(db_err)?;
        let mut rows: Vec<&(String, Row)> = page.rows.iter().collect();
        let rank = |tbl: &str| SEND_ORDER.iter().position(|n| track::table(n).map(|t| t.server) == Some(tbl)).unwrap_or(99);
        rows.sort_by_key(|(tbl, row)| (row.get("deleted_at").map(|v| !v.is_null()).unwrap_or(false), rank(tbl), row.get("sync_seq").and_then(|v| v.as_i64()).unwrap_or(0)));
        let (live, dead): (Vec<_>, Vec<_>) = rows.into_iter().partition(|(_, r)| r.get("deleted_at").map(|v| v.is_null()).unwrap_or(true));
        let scope = Scope::load(&c)?;
        let mut later: Vec<(&Table, &Row)> = Vec::new();
        for (tbl, row) in live {
            let Some(t) = track::by_server(tbl) else { continue };
            match apply_live(&c, t, row, &files, &scope, report)? {
                Live::Unresolved => {
                    let seq = row.get("sync_seq").and_then(|v| v.as_i64()).unwrap_or(0);
                    lowest_unresolved = Some(lowest_unresolved.map_or(seq, |l| l.min(seq)));
                }
                Live::Partial => later.push((t, row)),
                _ => {}
            }
        }
        // Leere Verweise auf Zeilen, die erst später im Stapel kamen (zwei Buckets, die aufeinander zeigen): nachtragen
        for (t, row) in later {
            let known = text(row, "id").map(|u| wire::local_of(&c, t.local, &u)).transpose()?.flatten();
            let srv = app_cols(row);
            track::applying(&c, |c| wire::from_wire(c, t, &srv, known.as_deref(), &files).map(|_| ()))?;
        }
        for (tbl, row) in dead.into_iter().rev() {
            let Some(t) = track::by_server(tbl) else { continue };
            apply_tombstone(&c, t, row, report)?;
        }
        let cursor = state_int(&c, "cursor")?.max(page.next);
        state_set(&c, "cursor", &cursor.to_string())?;
        tx.commit().map_err(db_err)?;
        if !page.more {
            break;
        }
        since = page.next;
    }
    let c = lock(db)?;
    state_set(&c, "retry_from", &lowest_unresolved.unwrap_or(0).to_string())?;
    Ok(())
}

/// Prüfsummen der Dateien, die für diese Seite heruntergeladen werden müssen
fn wanted_files(conn: &Connection, page: &Page) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for (tbl, row) in &page.rows {
        let Some(t) = track::by_server(tbl) else { continue };
        if !wire::spec(t.local).blob || row.get("deleted_at").map(|v| !v.is_null()).unwrap_or(false) {
            continue;
        }
        let (Some(uid), Some(sha)) = (text(row, "id"), text(row, "sha256")) else { continue };
        let rev = row.get("sync_rev").and_then(|v| v.as_i64()).unwrap_or(0);
        if let Some(k) = wire::local_of(conn, t.local, &uid)? {
            let (have, base) = map_state(conn, t, &k)?;
            let same = base.as_ref().and_then(|b| b.get("sha256")).and_then(|h| h.as_str()) == Some(wire::hash_of(&Value::String(sha.clone())).as_str());
            if wire::exists(conn, t, &k)? && (have.map(|h| h >= rev).unwrap_or(false) || same) {
                continue;
            }
        }
        if !out.contains(&sha) {
            out.push(sha);
        }
    }
    Ok(out)
}

// --- Auf den Stand des Servers umstellen -------------------------------------------------------------------------------

/// Ersetzt alles, was abgeglichen wird, durch den Stand des Servers: Der Rechner hat schon eigene Daten (zum Beispiel aus dem
/// alten Abgleich über einen Ordner), und sie sollen nicht neben die Daten des Servers treten (doppelte Einträge). Was nur auf
/// diesem Rechner bleibt, bleibt. Der Aufrufer sichert vorher die Datenbank. Danach holt der nächste Abgleich alles.
pub fn reset_to_server(conn: &Connection) -> Result<(), String> {
    let scope = Scope::load(conn)?;
    let tx = conn.unchecked_transaction().map_err(db_err)?;
    conn.execute_batch("PRAGMA defer_foreign_keys = ON").map_err(db_err)?;
    track::applying(conn, |c| {
        for t in ordered_tables().into_iter().rev() {
            let keys: Vec<String> = {
                let mut stmt = c.prepare(&format!("SELECT {} FROM {}", track::key_sql(t, t.local), t.local)).map_err(db_err)?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
                rows.collect::<Result<_, _>>().map_err(db_err)?
            };
            for key in keys.into_iter().filter(|k| !scope.is_local(t.local, k)) {
                c.execute(&format!("DELETE FROM {} WHERE {}", t.local, wire::key_where(t)), rusqlite::params_from_iter(wire::key_params(t, &key)?)).map_err(db_err)?;
            }
        }
        c.execute_batch("DELETE FROM sync_map; DELETE FROM sync_dirty; DELETE FROM sync_state WHERE key IN ('cursor', 'retry_from');").map_err(db_err)
    })?;
    tx.commit().map_err(db_err)
}

/// Wie viele Zeilen hier lägen im Abgleich (ohne Einstellungen und ohne das, was nur auf diesem Rechner bleibt)?
pub fn count_local(conn: &Connection) -> Result<i64, String> {
    let scope = Scope::load(conn)?;
    let mut n = 0;
    for t in ordered_tables() {
        if t.local == "settings" {
            continue;
        }
        let mut stmt = conn.prepare(&format!("SELECT {} FROM {}", track::key_sql(t, t.local), t.local)).map_err(db_err)?;
        let mut rows = stmt.query([]).map_err(db_err)?;
        while let Some(r) = rows.next().map_err(db_err)? {
            if !scope.is_local(t.local, &r.get::<_, String>(0).map_err(db_err)?) {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Wie viele lebende Zeilen (ohne Einstellungen) liegen auf dem Server? Gelöschtes zählt nicht: Ein Server, auf dem nur noch
/// Löschmarken stehen, gilt als leer.
pub fn count_remote(remote: &dyn Remote) -> Result<i64, String> {
    let (mut since, mut n) = (0, 0);
    loop {
        let page = remote.pull(since, 1000)?;
        n += page.rows.iter().filter(|(tbl, row)| tbl != "settings" && row.get("deleted_at").map(|d| d.is_null()).unwrap_or(true)).count() as i64;
        if !page.more {
            return Ok(n);
        }
        since = page.next;
    }
}

// --- Ganzer Abgleich --------------------------------------------------------------------------------------------------

/// Senden und Holen. Schlägt das Netz fehl, bleibt alles lokal unverändert in der Warteschlange.
pub fn sync(db: &Mutex<Connection>, remote: &dyn Remote) -> Result<Report, String> {
    let mut report = Report::default();
    for _ in 0..3 {
        let before = (report.sent, report.received, report.merged, report.copies, report.kept);
        // Erst holen: Was lokal noch offen ist, bleibt dabei unangetastet und schützt auch, was darunter hängt (eine neue
        // Unteraufgabe hält ihre Aufgabe am Leben, die woanders gelöscht wurde). Dann senden.
        pull_all(db, remote, &mut report)?;
        push_all(db, remote, &mut report)?;
        if before == (report.sent, report.received, report.merged, report.copies, report.kept) {
            break;
        }
    }
    report.pending = track::pending_count(&*lock(db)?)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    // --- Nachbau des Servers: dieselben Regeln wie `sync_push`/`sync_pull` (getestet in supabase/tests) ---

    struct Srv {
        vals: Row,
        rev: i64,
        seq: i64,
        deleted: bool,
    }

    #[derive(Default)]
    struct State {
        rows: BTreeMap<(String, String), Srv>,
        seq: i64,
        files: HashMap<String, Vec<u8>>,
        uploads: usize,
    }

    #[derive(Default)]
    struct Fake {
        st: Mutex<State>,
        offline: AtomicBool,
        drop_response: AtomicBool,
        hook: Mutex<Option<Box<dyn FnMut() + Send>>>,
    }

    fn json_row(key: &(String, String), s: &Srv) -> Row {
        let mut r = s.vals.clone();
        r.insert("id".into(), Value::String(key.1.clone()));
        r.insert("sync_rev".into(), s.rev.into());
        r.insert("sync_seq".into(), s.seq.into());
        r.insert("deleted_at".into(), if s.deleted { Value::String("2026-12-28T10:00:00Z".into()) } else { Value::Null });
        r
    }

    impl State {
        fn next(&mut self) -> i64 {
            self.seq += 1;
            self.seq
        }

        fn fk_ok(&self, tbl: &str, full: &Row) -> Result<(), String> {
            let t = track::by_server(tbl).ok_or("unbekannte Tabelle")?;
            for rf in wire::spec(t.local).refs {
                if let Some(Value::String(u)) = full.get(rf.col) {
                    let target = track::table(rf.to).unwrap().server;
                    if !self.rows.contains_key(&(target.to_string(), u.clone())) {
                        return Err(format!("foreign key {}: {u} unbekannt", rf.col));
                    }
                }
            }
            Ok(())
        }

        fn apply(&mut self, c: &Change) -> Outcome {
            let key = (c.tbl.clone(), c.id.clone());
            let out = |status: &str, s: Option<&Srv>, with_row: bool| Outcome {
                status: status.into(),
                rev: s.map(|s| s.rev),
                row: if with_row { s.map(|s| json_row(&key, s)) } else { None },
                error: None,
            };
            let err = |m: String| Outcome { status: "error".into(), rev: None, row: None, error: Some(m) };
            let existing = self.rows.get(&key);
            if existing.is_none() {
                if c.deleted {
                    return out("ok", None, false);
                }
                let full = c.full.clone().unwrap();
                if let Err(e) = self.fk_ok(&c.tbl, &full) {
                    return err(e);
                }
                let seq = self.next();
                self.rows.insert(key.clone(), Srv { vals: full, rev: 1, seq, deleted: false });
                return out("ok", self.rows.get(&key), false);
            }
            let (cur_rev, cur_deleted) = {
                let cur = existing.unwrap();
                (cur.rev, cur.deleted)
            };
            if c.deleted {
                if cur_deleted {
                    return out("ok", self.rows.get(&key), false);
                }
                if c.base_rev == Some(cur_rev) {
                    let seq = self.next();
                    let cur = self.rows.get_mut(&key).unwrap();
                    cur.deleted = true;
                    cur.rev += 1;
                    cur.seq = seq;
                    return out("ok", self.rows.get(&key), false);
                }
                return out("conflict", self.rows.get(&key), true);
            }
            let full = c.full.clone().unwrap();
            if let Err(e) = self.fk_ok(&c.tbl, &full) {
                return err(e);
            }
            if cur_deleted {
                let seq = self.next();
                let cur = self.rows.get_mut(&key).unwrap();
                cur.vals = full;
                cur.deleted = false;
                cur.rev += 1;
                cur.seq = seq;
                return out("resurrected", self.rows.get(&key), false);
            }
            if self.rows[&key].vals == full {
                return out("ok", self.rows.get(&key), false);
            }
            if c.base_rev == Some(cur_rev) {
                let seq = self.next();
                let cur = self.rows.get_mut(&key).unwrap();
                cur.vals = full;
                cur.rev += 1;
                cur.seq = seq;
                return out("ok", self.rows.get(&key), false);
            }
            if c.merge {
                let before = self.rows[&key].vals.clone();
                let mut merged = before.clone();
                for (k, v) in &c.patch {
                    merged.insert(k.clone(), v.clone());
                }
                if merged == before {
                    return out("ok", self.rows.get(&key), false);
                }
                let seq = self.next();
                let cur = self.rows.get_mut(&key).unwrap();
                cur.vals = merged;
                cur.rev += 1;
                cur.seq = seq;
                return out("merged", self.rows.get(&key), true);
            }
            out("conflict", self.rows.get(&key), true)
        }
    }

    impl Fake {
        /// Ein anderer Rechner ändert Spalten direkt (ohne eigenen Abgleich)
        fn edit(&self, tbl: &str, id: &str, cols: &[(&str, Value)]) {
            let mut st = self.st.lock().unwrap();
            let seq = st.next();
            let s = st.rows.get_mut(&(tbl.to_string(), id.to_string())).unwrap();
            for (k, v) in cols {
                s.vals.insert(k.to_string(), v.clone());
            }
            s.rev += 1;
            s.seq = seq;
        }

        fn id_of(&self, tbl: &str, col: &str, value: &str) -> String {
            let st = self.st.lock().unwrap();
            st.rows.iter().find(|((t, _), s)| t == tbl && s.vals.get(col).and_then(|v| v.as_str()) == Some(value)).map(|((_, id), _)| id.clone()).unwrap_or_else(|| panic!("{tbl} {col}={value} fehlt"))
        }

        fn get(&self, tbl: &str, col: &str, id: &str) -> Value {
            self.st.lock().unwrap().rows[&(tbl.to_string(), id.to_string())].vals[col].clone()
        }

        fn live(&self, tbl: &str) -> usize {
            self.st.lock().unwrap().rows.iter().filter(|((t, _), s)| t == tbl && !s.deleted).count()
        }

        fn rev(&self, tbl: &str, id: &str) -> i64 {
            self.st.lock().unwrap().rows[&(tbl.to_string(), id.to_string())].rev
        }

        fn is_deleted(&self, tbl: &str, id: &str) -> bool {
            self.st.lock().unwrap().rows[&(tbl.to_string(), id.to_string())].deleted
        }
    }

    impl Remote for Fake {
        fn push(&self, _d: &str, _n: &str, changes: &[Change]) -> Result<Vec<Outcome>, String> {
            if let Some(h) = self.hook.lock().unwrap().as_mut() {
                h();
            }
            if self.offline.load(Ordering::SeqCst) {
                return Err("offline".into());
            }
            let outcomes = {
                let mut st = self.st.lock().unwrap();
                changes.iter().map(|c| st.apply(c)).collect::<Vec<_>>()
            };
            if self.drop_response.swap(false, Ordering::SeqCst) {
                return Err("Antwort verloren".into());
            }
            Ok(outcomes)
        }

        fn pull(&self, since: i64, limit: i64) -> Result<Page, String> {
            if self.offline.load(Ordering::SeqCst) {
                return Err("offline".into());
            }
            let st = self.st.lock().unwrap();
            let mut rows: Vec<(i64, String, Row)> = st.rows.iter().filter(|(_, s)| s.seq > since).map(|(k, s)| (s.seq, k.0.clone(), json_row(k, s))).collect();
            rows.sort_by_key(|r| r.0);
            rows.truncate(limit as usize);
            let next = rows.last().map(|r| r.0).unwrap_or(since);
            let more = rows.len() as i64 == limit;
            Ok(Page { rows: rows.into_iter().map(|(_, t, r)| (t, r)).collect(), next, more })
        }

        fn upload(&self, sha: &str, bytes: &[u8]) -> Result<(), String> {
            if self.offline.load(Ordering::SeqCst) {
                return Err("offline".into());
            }
            let mut st = self.st.lock().unwrap();
            if !st.files.contains_key(sha) {
                st.files.insert(sha.into(), bytes.to_vec());
                st.uploads += 1;
            }
            Ok(())
        }

        fn download(&self, sha: &str) -> Result<Vec<u8>, String> {
            self.st.lock().unwrap().files.get(sha).cloned().ok_or_else(|| "Datei fehlt".to_string())
        }
    }

    // --- Rechner ---

    struct Dev(Mutex<Connection>);

    fn dev() -> Dev {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        Dev(Mutex::new(c))
    }

    impl Dev {
        fn run(&self, sql: &str) {
            self.0.lock().unwrap().execute_batch(sql).unwrap();
        }
        fn exec(&self, sql: &str, p: impl rusqlite::Params) {
            self.0.lock().unwrap().execute(sql, p).unwrap();
        }
        fn one<T: rusqlite::types::FromSql>(&self, sql: &str) -> T {
            self.0.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
        }
        fn sync(&self, fake: &Fake) -> Report {
            sync(&self.0, fake).unwrap()
        }
        fn pending(&self) -> i64 {
            track::pending_count(&self.0.lock().unwrap()).unwrap()
        }
    }

    /// Ein Datensatz, der jede abgeglichene Tabelle berührt
    fn sample(a: &Dev) {
        a.run(
            "INSERT INTO buckets (name) VALUES ('Offen');
             INSERT INTO events (title, starts_at, ends_at) VALUES ('Termin', '2026-01-01 10:00:00', '2026-01-01 11:00:00');
             INSERT INTO tasks (bucket_id, event_id, title, done) VALUES (1, 1, 'Aufgabe', 1);
             INSERT INTO subtasks (task_id, title) VALUES (1, 'Schritt');
             INSERT INTO doc_images (mime, data) VALUES ('image/png', x'010203');
             INSERT INTO attachments (name, size, data) VALUES ('a.txt', 2, x'6162');
             INSERT INTO doc_pages (title, kind) VALUES ('Ordner', 'folder');
             INSERT INTO doc_pages (parent_id, title, content) VALUES (1, 'Seite', '<p><img data-image-id=\"1\"><a data-file-id=\"1\">a</a></p>');
             INSERT INTO notes (title, content) VALUES ('Notiz', '<p data-file-id=\"1\"></p>');
             INSERT INTO strategies (title, doc) VALUES ('Diagramm', '{\"nodes\":[{\"id\":\"n\",\"link\":{\"kind\":\"doc\",\"id\":2,\"url\":\"\"}}],\"edges\":[]}');
             INSERT INTO assistant_projects (name, doc_id) VALUES ('Projekt', 2);
             INSERT INTO assistant_project_files (project_id, attachment_id) VALUES (1, 1);
             INSERT INTO plans (project_id, title) VALUES (1, 'Plan');
             INSERT INTO plan_steps (plan_id, title) VALUES (1, 'Schritt 1');
             INSERT INTO settings (key, value) VALUES ('profile_first_name', 'Armin');
             INSERT INTO settings (key, value) VALUES ('assistant_claude_path', 'C:/claude.exe');",
        );
    }

    fn ok(r: Report) -> Report {
        assert!(r.errors.is_empty(), "Fehler: {:?}", r.errors);
        r
    }

    #[test]
    fn everything_travels_parents_first_and_a_new_computer_gets_it_all() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        sample(&a);
        let r = ok(a.sync(&srv));
        assert_eq!(r.pending, 0);
        assert_eq!(srv.live("tasks"), 1);
        assert_eq!(srv.live("settings"), 1, "nur Einstellungen für alle Rechner");
        assert_eq!(srv.get("tasks", "done", &srv.id_of("tasks", "title", "Aufgabe")), Value::Bool(true));
        assert_eq!(r.sent, 15, "alles außer dem rechnerbezogenen Pfad");

        let r = ok(b.sync(&srv));
        assert_eq!(r.pending, 0, "Geholtes steht nicht in der Warteschlange");
        assert_eq!(r.received, 15);
        let linked: String = b.one("SELECT b.name FROM tasks t JOIN buckets b ON b.id = t.bucket_id");
        assert_eq!(linked, "Offen");
        assert_eq!(b.one::<i64>("SELECT done FROM tasks"), 1);
        assert_eq!(b.one::<String>("SELECT e.title FROM tasks t JOIN events e ON e.id = t.event_id"), "Termin");
        assert_eq!(b.one::<String>("SELECT p.title FROM doc_pages p WHERE parent_id IS NOT NULL AND parent_id = (SELECT id FROM doc_pages WHERE kind = 'folder')"), "Seite");
        assert_eq!(b.one::<Vec<u8>>("SELECT data FROM doc_images"), vec![1, 2, 3]);
        let img: i64 = b.one("SELECT id FROM doc_images");
        let page: String = b.one("SELECT content FROM doc_pages WHERE kind = 'page'");
        assert!(page.contains(&format!("data-image-id=\"{img}\"")), "{page}");
        let doc: String = b.one("SELECT doc FROM strategies");
        let page_id: i64 = b.one("SELECT id FROM doc_pages WHERE kind = 'page'");
        assert!(doc.contains(&format!("\"id\":{page_id}")), "{doc}");
        assert_eq!(b.one::<String>("SELECT value FROM settings WHERE key = 'profile_first_name'"), "Armin");
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM settings WHERE key = 'assistant_claude_path'"), 0);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM assistant_project_files"), 1);

        // Nichts Neues: nichts passiert, nichts wird zurückgeschickt
        let before = srv.rev("tasks", &srv.id_of("tasks", "title", "Aufgabe"));
        for d in [&a, &b] {
            let r = ok(d.sync(&srv));
            assert_eq!((r.sent, r.received, r.pending), (0, 0, 0));
        }
        assert_eq!(srv.rev("tasks", &srv.id_of("tasks", "title", "Aufgabe")), before);
    }

    #[test]
    fn offline_work_is_queued_and_goes_out_when_the_network_is_back() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO buckets (name) VALUES ('B'); INSERT INTO tasks (bucket_id, title) VALUES (1, 'T');");
        ok(a.sync(&srv));
        srv.offline.store(true, Ordering::SeqCst);
        a.run("UPDATE tasks SET title = 'Offline geändert' WHERE id = 1; INSERT INTO tasks (title) VALUES ('Neu offline');");
        assert!(sync(&a.0, &srv).is_err());
        assert_eq!(a.pending(), 2, "nichts geht verloren");
        assert_eq!(a.one::<String>("SELECT title FROM tasks WHERE id = 1"), "Offline geändert");
        srv.offline.store(false, Ordering::SeqCst);
        assert_eq!(ok(a.sync(&srv)).pending, 0);
        assert_eq!(srv.live("tasks"), 2);
        assert_eq!(srv.get("tasks", "title", &srv.id_of("tasks", "title", "Offline geändert")), "Offline geändert");
    }

    #[test]
    fn getting_new_data_never_overwrites_unsent_local_changes() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        a.run("INSERT INTO tasks (title, position) VALUES ('Aufgabe', 1);");
        ok(a.sync(&srv));
        ok(b.sync(&srv));

        // B arbeitet offline an Titel und Beschreibung, A ändert inzwischen Titel und Position und sendet
        b.run("UPDATE tasks SET title = 'Titel von B', description = 'Text von B'");
        a.run("UPDATE tasks SET title = 'Titel von A', position = 7");
        ok(a.sync(&srv));

        let r = ok(b.sync(&srv));
        assert_eq!(b.one::<String>("SELECT title FROM tasks"), "Titel von B", "eigene Änderung bleibt");
        assert_eq!(b.one::<String>("SELECT description FROM tasks"), "Text von B");
        assert_eq!(b.one::<i64>("SELECT position FROM tasks"), 7, "fremde Änderung an einer anderen Spalte kommt dazu");
        assert!(r.merged >= 1);
        assert_eq!(r.pending, 0);

        ok(a.sync(&srv));
        assert_eq!(a.one::<String>("SELECT title FROM tasks"), "Titel von B");
        assert_eq!(a.one::<String>("SELECT description FROM tasks"), "Text von B");
        assert_eq!(a.one::<i64>("SELECT position FROM tasks"), 7);
    }

    #[test]
    fn concurrent_edits_of_a_note_keep_the_server_version_and_save_the_other_as_a_copy() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        a.run("INSERT INTO notes (title, content, plain) VALUES ('Plan', '<p>Start</p>', 'Start')");
        ok(a.sync(&srv));
        ok(b.sync(&srv));
        a.run("UPDATE notes SET content = '<p>Fassung A</p>', plain = 'Fassung A'");
        b.run("UPDATE notes SET content = '<p>Fassung B</p>', plain = 'Fassung B'");
        ok(a.sync(&srv));

        let r = ok(b.sync(&srv));
        assert_eq!(r.copies, 1);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM notes"), 2);
        assert_eq!(b.one::<String>("SELECT content FROM notes WHERE title = 'Plan'"), "<p>Fassung A</p>", "Der Server gilt");
        let copy: String = b.one("SELECT content FROM notes WHERE title LIKE 'Plan (Konflikt%'");
        assert_eq!(copy, "<p>Fassung B</p>", "die eigene Arbeit bleibt erhalten");
        assert_eq!(r.pending, 0, "die Kopie ist schon gesendet");
        assert_eq!(srv.live("notes"), 2);

        ok(a.sync(&srv));
        assert_eq!(a.one::<i64>("SELECT COUNT(*) FROM notes"), 2, "A sieht die Kopie ebenfalls");
    }

    #[test]
    fn editing_beats_deleting_in_both_orders() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        a.run("INSERT INTO tasks (title) VALUES ('X'); INSERT INTO tasks (title) VALUES ('Y');");
        ok(a.sync(&srv));
        ok(b.sync(&srv));

        // X: A löscht und sendet zuerst, B hatte inzwischen bearbeitet
        a.run("DELETE FROM tasks WHERE title = 'X'");
        ok(a.sync(&srv));
        b.run("UPDATE tasks SET description = 'wichtig' WHERE title = 'X'");
        let r = ok(b.sync(&srv));
        assert!(r.kept >= 1);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM tasks WHERE title = 'X'"), 1, "bearbeitet: bleibt");
        assert!(!srv.is_deleted("tasks", &srv.id_of("tasks", "title", "X")), "und kommt auf dem Server zurück");
        ok(a.sync(&srv));
        assert_eq!(a.one::<String>("SELECT description FROM tasks WHERE title = 'X'"), "wichtig");

        // Y: B bearbeitet und sendet zuerst, A löscht mit veraltetem Stand
        b.run("UPDATE tasks SET description = 'neu' WHERE title = 'Y'");
        ok(b.sync(&srv));
        a.run("DELETE FROM tasks WHERE title = 'Y'");
        ok(a.sync(&srv));
        assert_eq!(a.one::<i64>("SELECT COUNT(*) FROM tasks WHERE title = 'Y'"), 1, "die Löschung wird zurückgenommen");
        assert_eq!(a.one::<String>("SELECT description FROM tasks WHERE title = 'Y'"), "neu");
        assert_eq!(a.pending(), 0);
        assert!(!srv.is_deleted("tasks", &srv.id_of("tasks", "title", "Y")));
    }

    #[test]
    fn deletions_arrive_with_their_children() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        a.run("INSERT INTO tasks (title) VALUES ('T'); INSERT INTO subtasks (task_id, title) VALUES (1, 'S1'), (1, 'S2');");
        ok(a.sync(&srv));
        ok(b.sync(&srv));
        a.run("DELETE FROM tasks");
        ok(a.sync(&srv));
        assert_eq!(srv.live("subtasks"), 0);
        ok(b.sync(&srv));
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM tasks"), 0);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM subtasks"), 0);
        assert_eq!(b.pending(), 0);
    }

    #[test]
    fn unsent_work_below_a_remotely_deleted_row_keeps_it_alive() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        a.run("INSERT INTO tasks (title) VALUES ('T')");
        ok(a.sync(&srv));
        ok(b.sync(&srv));
        a.run("DELETE FROM tasks");
        ok(a.sync(&srv));
        b.run("INSERT INTO subtasks (task_id, title) VALUES (1, 'Neu und noch nicht gesendet')");
        let r = ok(b.sync(&srv));
        assert!(r.kept >= 1);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM subtasks"), 1, "die neue Arbeit bleibt");
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM tasks"), 1, "samt der Aufgabe, an der sie hängt");
        assert_eq!(srv.live("tasks"), 1);
        assert_eq!(srv.live("subtasks"), 1);
        ok(a.sync(&srv));
        assert_eq!(a.one::<i64>("SELECT COUNT(*) FROM subtasks"), 1);
    }

    #[test]
    fn local_only_stays_home_and_switching_it_removes_the_server_copy() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO doc_pages (title, kind, local_only) VALUES ('Privat', 'folder', 1); INSERT INTO doc_pages (parent_id, title) VALUES (1, 'Darin'); INSERT INTO doc_pages (title) VALUES ('Öffentlich');");
        ok(a.sync(&srv));
        assert_eq!(srv.live("doc_pages"), 1, "nur die Seite außerhalb des lokalen Ordners");

        // Ordner wird synchronisiert: er und seine Seite gehen hinaus
        a.run("UPDATE doc_pages SET local_only = 0 WHERE id = 1");
        ok(a.sync(&srv));
        assert_eq!(srv.live("doc_pages"), 3);

        // und wieder lokal: auch die Seite darin (nur durch Vererbung lokal) verschwindet vom Server
        a.run("UPDATE doc_pages SET local_only = 1 WHERE id = 1");
        let r = ok(a.sync(&srv));
        assert_eq!(srv.live("doc_pages"), 1);
        assert_eq!(a.one::<i64>("SELECT COUNT(*) FROM doc_pages"), 3, "lokal bleibt alles");
        assert_eq!(r.pending, 0);
    }

    #[test]
    fn cycles_and_back_references_still_reach_the_server() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        // zwei Buckets verweisen aufeinander; eine Seite liegt unter einer später angelegten
        a.run(
            "INSERT INTO buckets (name) VALUES ('A'), ('B');
             UPDATE buckets SET on_complete_bucket_id = 2 WHERE id = 1;
             UPDATE buckets SET on_complete_bucket_id = 1 WHERE id = 2;
             INSERT INTO doc_pages (title) VALUES ('Kind'), ('Eltern');
             UPDATE doc_pages SET parent_id = 2 WHERE id = 1;",
        );
        let r = ok(a.sync(&srv));
        assert_eq!(r.pending, 0);
        assert_eq!(srv.live("buckets"), 2);
        let (ida, idb) = (srv.id_of("buckets", "name", "A"), srv.id_of("buckets", "name", "B"));
        assert_eq!(srv.get("buckets", "on_complete_bucket_id", &ida), Value::String(idb.clone()));
        assert_eq!(srv.get("buckets", "on_complete_bucket_id", &idb), Value::String(ida));
        assert_eq!(srv.get("doc_pages", "parent_id", &srv.id_of("doc_pages", "title", "Kind")), Value::String(srv.id_of("doc_pages", "title", "Eltern")));

        ok(b.sync(&srv));
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM buckets WHERE on_complete_bucket_id IS NOT NULL"), 2);
        assert_eq!(b.one::<String>("SELECT p.title FROM doc_pages c JOIN doc_pages p ON p.id = c.parent_id WHERE c.title = 'Kind'"), "Eltern");
    }

    #[test]
    fn files_are_uploaded_once_per_content() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO doc_images (mime, data) VALUES ('image/png', x'AA'), ('image/png', x'AA'), ('image/png', x'BB');");
        ok(a.sync(&srv));
        assert_eq!(srv.st.lock().unwrap().uploads, 2);
        assert_eq!(srv.live("doc_images"), 3);
    }

    #[test]
    fn a_change_made_while_the_request_is_in_flight_is_not_lost() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO tasks (title, position) VALUES ('Alt', 1)");
        ok(a.sync(&srv));
        a.run("UPDATE tasks SET title = 'Gesendet'");
        let conn = a.0.lock().unwrap();
        drop(conn);
        let shared = std::sync::Arc::new(a);
        let h = shared.clone();
        *srv.hook.lock().unwrap() = Some(Box::new(move || {
            // während des Sendens ändert der Nutzer weiter
            h.run("UPDATE tasks SET title = 'Danach geändert', position = 9");
        }));
        let r = ok(shared.sync(&srv));
        *srv.hook.lock().unwrap() = None;
        assert_eq!(r.pending, 0);
        let id = srv.id_of("tasks", "title", "Danach geändert");
        assert_eq!(srv.get("tasks", "position", &id), 9);
        assert_eq!(shared.one::<String>("SELECT title FROM tasks"), "Danach geändert");
    }

    #[test]
    fn a_lost_response_does_not_duplicate_or_conflict() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO notes (title, content) VALUES ('N', '<p>x</p>')");
        srv.drop_response.store(true, Ordering::SeqCst);
        assert!(sync(&a.0, &srv).is_err());
        assert_eq!(a.pending(), 1, "der Client weiß nichts vom Erfolg");
        let r = ok(a.sync(&srv));
        assert_eq!((r.pending, r.copies), (0, 0));
        assert_eq!(srv.live("notes"), 1);
        assert_eq!(srv.rev("notes", &srv.id_of("notes", "title", "N")), 1);
        assert_eq!(a.one::<i64>("SELECT COUNT(*) FROM notes"), 1);
    }

    #[test]
    fn rows_without_bookkeeping_after_a_restored_backup_are_picked_up() {
        let (a, srv) = (dev(), Fake::default());
        // Zeile ohne Eintrag in der Warteschlange und ohne Zuordnung (zum Beispiel aus einer älteren Sicherung)
        a.run("INSERT INTO tasks (title) VALUES ('Alt'); DELETE FROM sync_dirty; DELETE FROM sync_map;");
        ok(a.sync(&srv));
        assert_eq!(srv.live("tasks"), 1);
    }

    // --- Vertrag mit den echten SQL-Funktionen (supabase/tests/contract.mjs ruft diese Tests auf) ---

    /// Nimmt alles an und schreibt auf, was gesendet wurde
    struct Recorder(Mutex<Vec<Value>>);

    impl Remote for Recorder {
        fn push(&self, _d: &str, _n: &str, changes: &[Change]) -> Result<Vec<Outcome>, String> {
            self.0.lock().unwrap().extend(changes.iter().map(crate::cloud::change_json));
            Ok(changes.iter().map(|_| Outcome { status: "ok".into(), rev: Some(1), row: None, error: None }).collect())
        }
        fn pull(&self, since: i64, _l: i64) -> Result<Page, String> {
            Ok(Page { rows: vec![], next: since, more: false })
        }
        fn upload(&self, _s: &str, _b: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn download(&self, _s: &str) -> Result<Vec<u8>, String> {
            Err("nicht vorgesehen".into())
        }
    }

    /// Spielt die Antwort von `sync_pull` ab
    struct Replay(Page);

    impl Remote for Replay {
        fn push(&self, _d: &str, _n: &str, c: &[Change]) -> Result<Vec<Outcome>, String> {
            assert!(c.is_empty(), "nach dem Holen darf nichts zu senden sein");
            Ok(vec![])
        }
        fn pull(&self, since: i64, _l: i64) -> Result<Page, String> {
            Ok(if since == 0 { Page { rows: self.0.rows.clone(), next: self.0.next, more: false } } else { Page { rows: vec![], next: since, more: false } })
        }
        fn upload(&self, _s: &str, _b: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn download(&self, sha: &str) -> Result<Vec<u8>, String> {
            [vec![1u8, 2, 3], b"ab".to_vec()].into_iter().find(|b| wire::sha256_hex(b) == sha).ok_or_else(|| "unbekannte Datei".to_string())
        }
    }

    #[test]
    fn contract_export() {
        let Ok(dir) = std::env::var("WZ_CONTRACT_DIR") else { return };
        let a = dev();
        sample(&a);
        let rec = Recorder(Mutex::new(vec![]));
        ok(sync(&a.0, &rec).unwrap());
        let changes = rec.0.lock().unwrap().clone();
        assert!(changes.len() >= 15);
        std::fs::write(format!("{dir}/changes.json"), serde_json::to_string(&changes).unwrap()).unwrap();
    }

    #[test]
    fn contract_import() {
        let Ok(dir) = std::env::var("WZ_CONTRACT_DIR") else { return };
        let v: Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/pull.json")).unwrap()).unwrap();
        let rows = v["rows"].as_array().unwrap().iter().map(|e| (e["tbl"].as_str().unwrap().to_string(), e["row"].as_object().unwrap().clone())).collect();
        let page = Page { rows, next: v["next"].as_i64().unwrap(), more: false };
        let b = dev();
        let r = ok(sync(&b.0, &Replay(page)).unwrap());
        assert_eq!(r.unresolved, 0);
        assert_eq!(r.pending, 0);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM tasks WHERE done = 1"), 1);
        assert_eq!(b.one::<Vec<u8>>("SELECT data FROM doc_images"), vec![1, 2, 3]);
        assert_eq!(b.one::<String>("SELECT value FROM settings WHERE key = 'profile_first_name'"), "Armin");
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM assistant_project_files"), 1);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM plan_steps"), 1);
    }

    #[test]
    fn switching_a_computer_with_old_data_to_the_server_creates_no_duplicates() {
        let (a, b, srv) = (dev(), dev(), Fake::default());
        sample(&a);
        ok(a.sync(&srv));
        // B hat dieselben Daten aus der Zeit vor dem Server (andere Nummern, nie abgeglichen) und eine Seite nur für sich
        b.run("INSERT INTO tasks (title) VALUES ('Altlast'); INSERT INTO doc_pages (title, local_only) VALUES ('Privat', 1);");
        assert_eq!(count_local(&b.0.lock().unwrap()).unwrap(), 1, "die lokale Seite zählt nicht");
        assert_eq!(count_remote(&srv).unwrap(), 14, "ohne die Einstellung");
        reset_to_server(&b.0.lock().unwrap()).unwrap();
        assert_eq!(b.pending(), 0);
        let r = ok(b.sync(&srv));
        assert_eq!(r.pending, 0);
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM tasks"), 1, "nur der Stand des Servers");
        assert_eq!(b.one::<String>("SELECT title FROM tasks"), "Aufgabe");
        assert_eq!(b.one::<i64>("SELECT COUNT(*) FROM doc_pages WHERE title = 'Privat'"), 1, "Lokales bleibt");
        assert_eq!(srv.live("tasks"), 1, "der Server hat nichts Neues bekommen");
        assert_eq!(srv.live("doc_pages"), 2);
    }

    #[test]
    fn a_server_with_only_deleted_rows_counts_as_empty() {
        let (a, srv) = (dev(), Fake::default());
        a.run("INSERT INTO tasks (title) VALUES ('Test')");
        ok(a.sync(&srv));
        assert_eq!(count_remote(&srv).unwrap(), 1);
        a.run("DELETE FROM tasks");
        ok(a.sync(&srv));
        assert_eq!(count_remote(&srv).unwrap(), 0);
        assert_eq!(count_local(&a.0.lock().unwrap()).unwrap(), 0);
    }
}
